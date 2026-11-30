//! Nonblocking Redis mirror for server-authoritative player state.
//!
//! Gameplay owns the authoritative `PlayerState` in memory. This module only
//! mirrors snapshots to Redis on a best-effort background path; Redis failures
//! must not block or reject already-accepted server state changes.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use tokio::sync::{mpsc, oneshot};
use xlqy3_shared::models::PlayerState;

#[derive(Debug, Clone)]
pub(crate) struct SnapshotSink {
    pending: Arc<Mutex<SnapshotBatch>>,
    wake_tx: mpsc::Sender<Wake>,
}

#[derive(Debug)]
enum Wake {
    Hint,
    /// A barrier is acknowledged only after all preceding and currently
    /// pending snapshots have completed their storage writes.
    Flush(oneshot::Sender<Result<(), String>>),
}

#[derive(Debug, Clone)]
enum SnapshotCommand {
    Player {
        account: String,
        revision_hint: i64,
        player: PlayerState,
    },
    GuildRegistry {
        revision_hint: i64,
        registry: crate::guild::GuildRegistry,
    },
    /// Reward ledger rows: appended in order, never coalesced.
    RewardLedger(Vec<crate::rewards::ledger::RewardLedgerEntry>),
}

impl SnapshotSink {
    pub(crate) fn start(storage_url: String) -> Self {
        let pending = Arc::new(Mutex::new(SnapshotBatch::default()));
        let worker_pending = Arc::clone(&pending);
        // A wakeup is only a hint. The pending map owns the latest snapshot
        // for every character, so more queued notifications add no value.
        let (wake_tx, mut wake_rx) = mpsc::channel(1);
        tokio::spawn(async move {
            let mut first_failure: Option<String> = None;
            while let Some(wake) = wake_rx.recv().await {
                let latest = {
                    let mut pending = worker_pending
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    std::mem::take(&mut *pending)
                };

                if !latest.is_empty() {
                    let storage_url = storage_url.clone();
                    let join =
                        tokio::task::spawn_blocking(move || mirror_batch(&storage_url, latest))
                            .await;
                    let result = match join {
                        Ok((result, unwritten_ledger)) => {
                            if !unwritten_ledger.is_empty() {
                                // Keep unwritten ledger rows for the next
                                // batch, ahead of anything queued since.
                                let mut pending = worker_pending
                                    .lock()
                                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                                let newer = std::mem::replace(
                                    &mut pending.reward_ledger,
                                    unwritten_ledger,
                                );
                                pending.reward_ledger.extend(newer);
                            }
                            result
                        }
                        Err(error) => Err(format!("snapshot mirror worker panicked: {error}")),
                    };
                    if let Err(error) = result {
                        tracing::warn!(%error, "snapshot mirror batch failed");
                        first_failure.get_or_insert(error);
                    }
                }
                if let Wake::Flush(reply) = wake {
                    let result = first_failure.clone().map_or(Ok(()), Err);
                    let _ = reply.send(result);
                }
            }
        });
        Self { pending, wake_tx }
    }

    pub(crate) fn snapshot_player(
        &self,
        account: impl Into<String>,
        revision_hint: i64,
        player: &PlayerState,
    ) {
        {
            let mut pending = self
                .pending
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            pending.absorb(SnapshotCommand::Player {
                account: account.into(),
                revision_hint,
                player: player.clone(),
            });
        }
        let _ = self.wake_tx.try_send(Wake::Hint);
    }

    pub(crate) fn snapshot_guild_registry(
        &self,
        revision_hint: i64,
        registry: &crate::guild::GuildRegistry,
    ) {
        {
            let mut pending = self
                .pending
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            pending.absorb(SnapshotCommand::GuildRegistry {
                revision_hint,
                registry: registry.clone(),
            });
        }
        let _ = self.wake_tx.try_send(Wake::Hint);
    }

    /// Queue reward ledger rows behind the snapshots already pending.
    pub(crate) fn append_reward_ledger(
        &self,
        entries: Vec<crate::rewards::ledger::RewardLedgerEntry>,
    ) {
        if entries.is_empty() {
            return;
        }
        {
            let mut pending = self
                .pending
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            pending.absorb(SnapshotCommand::RewardLedger(entries));
        }
        let _ = self.wake_tx.try_send(Wake::Hint);
    }

    /// Call after snapshot producers have stopped. This is an actual storage
    /// completion barrier, not a timer or a check that the pending map is empty.
    pub(crate) async fn flush(&self) -> anyhow::Result<()> {
        let (reply, ack) = oneshot::channel();
        self.wake_tx
            .send(Wake::Flush(reply))
            .await
            .map_err(|_| anyhow::anyhow!("snapshot mirror worker stopped before flush"))?;
        ack.await
            .map_err(|_| anyhow::anyhow!("snapshot mirror worker dropped flush acknowledgement"))?
            .map_err(anyhow::Error::msg)
    }
}

/// Returns the storage result and the ledger rows that were not written.
fn mirror_batch(
    storage_url: &str,
    latest: SnapshotBatch,
) -> (
    Result<(), String>,
    Vec<crate::rewards::ledger::RewardLedgerEntry>,
) {
    let mut first_failure = None;
    let mut unwritten_ledger = Vec::new();
    if !latest.reward_ledger.is_empty() {
        if let Err(error) = crate::db::append_reward_ledger(storage_url, &latest.reward_ledger) {
            tracing::warn!(%error, rows = latest.reward_ledger.len(), "failed to append reward ledger");
            first_failure.get_or_insert_with(|| error.to_string());
            unwritten_ledger = latest.reward_ledger;
        }
    }
    for ((account, _character), (revision_hint, player)) in latest.players {
        if let Err(error) =
            crate::db::mirror_player_snapshot(storage_url, &account, revision_hint.max(0), &player)
        {
            tracing::warn!(character = %player.name, %error, "failed to mirror player snapshot");
            first_failure.get_or_insert_with(|| error.to_string());
        }
    }
    if let Some((revision_hint, registry)) = latest.guild_registry {
        if let Err(error) =
            crate::db::mirror_guild_registry_snapshot(storage_url, revision_hint.max(0), &registry)
        {
            tracing::warn!(%error, "failed to mirror guild registry snapshot");
            first_failure.get_or_insert_with(|| error.to_string());
        }
    }
    (first_failure.map_or(Ok(()), Err), unwritten_ledger)
}

#[derive(Debug, Default)]
struct SnapshotBatch {
    players: HashMap<(String, String), (i64, PlayerState)>,
    guild_registry: Option<(i64, crate::guild::GuildRegistry)>,
    reward_ledger: Vec<crate::rewards::ledger::RewardLedgerEntry>,
}

impl SnapshotBatch {
    fn is_empty(&self) -> bool {
        self.players.is_empty() && self.guild_registry.is_none() && self.reward_ledger.is_empty()
    }

    fn absorb(&mut self, command: SnapshotCommand) {
        match command {
            SnapshotCommand::Player {
                account,
                revision_hint,
                player,
            } => {
                let character = player.name.clone();
                let key = (account, character);
                match self.players.entry(key) {
                    std::collections::hash_map::Entry::Vacant(entry) => {
                        entry.insert((revision_hint, player));
                    }
                    std::collections::hash_map::Entry::Occupied(mut entry)
                        if revision_hint >= entry.get().0 =>
                    {
                        entry.insert((revision_hint, player));
                    }
                    std::collections::hash_map::Entry::Occupied(_) => {}
                }
            }
            SnapshotCommand::GuildRegistry {
                revision_hint,
                registry,
            } => {
                if self
                    .guild_registry
                    .as_ref()
                    .is_none_or(|(current, _)| revision_hint >= *current)
                {
                    self.guild_registry = Some((revision_hint, registry));
                }
            }
            SnapshotCommand::RewardLedger(entries) => self.reward_ledger.extend(entries),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::{SnapshotBatch, SnapshotCommand, SnapshotSink, Wake};
    use redis::Commands;
    use tokio::sync::mpsc;
    use xlqy3_shared::models::PlayerState;

    #[test]
    fn snapshot_batch_keeps_only_latest_player_snapshot() {
        let mut first = PlayerState::default();
        first.name = "角色一".to_string();
        first.gold = 1;

        let mut second = first.clone();
        second.gold = 99;

        let mut batch = SnapshotBatch::default();
        batch.absorb(SnapshotCommand::Player {
            account: "account-a".to_string(),
            revision_hint: 10,
            player: first,
        });
        batch.absorb(SnapshotCommand::Player {
            account: "account-a".to_string(),
            revision_hint: 11,
            player: second,
        });
        let mut delayed_stale = PlayerState::default();
        delayed_stale.name = "角色一".to_string();
        delayed_stale.gold = 2;
        batch.absorb(SnapshotCommand::Player {
            account: "account-a".to_string(),
            revision_hint: 10,
            player: delayed_stale,
        });

        assert_eq!(batch.players.len(), 1);
        let (_, player) = batch
            .players
            .get(&("account-a".to_string(), "角色一".to_string()))
            .expect("latest player snapshot");
        assert_eq!(player.gold, 99);
    }

    #[test]
    fn snapshot_producer_bounds_wakeups_and_pending_state() {
        let pending = Arc::new(Mutex::new(SnapshotBatch::default()));
        let (wake_tx, mut wake_rx) = mpsc::channel(1);
        let sink = SnapshotSink {
            pending: Arc::clone(&pending),
            wake_tx,
        };
        let mut player = PlayerState {
            name: "角色一".to_string(),
            gold: 1,
            ..PlayerState::default()
        };

        sink.snapshot_player("account-a", 10, &player);
        player.gold = 99;
        sink.snapshot_player("account-a", 11, &player);

        assert!(matches!(wake_rx.try_recv(), Ok(Wake::Hint)));
        assert!(wake_rx.try_recv().is_err(), "only one wakeup is retained");
        let pending = pending
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        assert_eq!(pending.players.len(), 1);
        let (revision, player) = pending
            .players
            .get(&("account-a".to_string(), "角色一".to_string()))
            .expect("latest pending player snapshot");
        assert_eq!(*revision, 11);
        assert_eq!(player.gold, 99);
    }

    #[tokio::test]
    async fn empty_flush_waits_for_worker_ack_without_a_storage_connection() {
        // Arrange: no Redis service is required for an empty batch.
        let sink = SnapshotSink::start("redis://127.0.0.1:1/0#flush-test".into());

        // Act
        let result = sink.flush().await;

        // Assert
        assert!(result.is_ok(), "empty flush should acknowledge: {result:?}");
    }

    #[tokio::test]
    async fn flush_rejects_a_failed_durable_mirror() {
        // Arrange: port 1 is deliberately not a Redis service. The queued
        // guild snapshot must be attempted before the barrier can answer.
        let sink = SnapshotSink::start("redis://127.0.0.1:1/0#flush-failure".into());
        sink.snapshot_guild_registry(0, &crate::guild::GuildRegistry::new());

        // Act
        let result = tokio::time::timeout(std::time::Duration::from_secs(5), sink.flush()).await;

        // Assert
        assert!(
            matches!(result, Ok(Err(_))),
            "failed mirror must deny the flush acknowledgement"
        );
    }

    #[test]
    fn snapshot_batch_keeps_only_latest_guild_registry() {
        let mut first = crate::guild::GuildRegistry::new();
        let mut founder = PlayerState {
            name: "掌门".into(),
            fame: 30,
            ..PlayerState::default()
        };
        first.create("测试帮", &mut founder).unwrap();
        let mut second = first.clone();
        second.guilds.get_mut("测试帮").unwrap().money = 99;

        let mut batch = SnapshotBatch::default();
        batch.absorb(SnapshotCommand::GuildRegistry {
            revision_hint: 10,
            registry: first,
        });
        batch.absorb(SnapshotCommand::GuildRegistry {
            revision_hint: 11,
            registry: second,
        });
        let (revision, registry) = batch.guild_registry.as_ref().unwrap();
        assert_eq!(*revision, 11);
        assert_eq!(registry.guilds["测试帮"].money, 99);
    }

    #[tokio::test]
    async fn nonblocking_sink_mirrors_latest_guild_registry_to_real_redis() {
        let redis_base =
            std::env::var("XLQY_REDIS_URL").unwrap_or_else(|_| "redis://127.0.0.1:6379/0".into());
        let redis_url = redis_base.split('#').next().unwrap_or(&redis_base);
        let prefix = format!("xlqy3_guild_sink_test_{}", uuid::Uuid::new_v4());
        let storage_url = format!("{redis_url}#{prefix}");
        let Ok(client) = redis::Client::open(redis_url) else {
            eprintln!("skipping Redis snapshot sink test because Redis is unavailable");
            return;
        };
        let Ok(mut connection) = client.get_connection() else {
            eprintln!("skipping Redis snapshot sink test because Redis is unavailable");
            return;
        };

        let mut first = crate::guild::GuildRegistry::new();
        let mut founder = PlayerState {
            name: "掌门".into(),
            fame: 30,
            ..PlayerState::default()
        };
        first.create("测试帮", &mut founder).unwrap();
        let mut latest = first.clone();
        latest.guilds.get_mut("测试帮").unwrap().money = 88_888;

        let sink = SnapshotSink::start(storage_url.clone());
        sink.snapshot_guild_registry(0, &first);
        sink.snapshot_guild_registry(1, &latest);

        let mut recovered = None;
        for _ in 0..100 {
            if let Ok(loaded) = crate::db::load_guild_registry(&storage_url) {
                if loaded.registry.guilds.get("测试帮").is_some() {
                    recovered = Some(loaded);
                    break;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        let recovered = recovered.expect("background guild snapshot reached Redis");
        assert_eq!(recovered.registry.guilds["测试帮"].money, 88_888);

        let keys: Vec<String> = connection
            .scan_match(format!("{prefix}:*"))
            .unwrap()
            .collect();
        if !keys.is_empty() {
            let _: () = redis::cmd("DEL").arg(keys).query(&mut connection).unwrap();
        }
    }
}
