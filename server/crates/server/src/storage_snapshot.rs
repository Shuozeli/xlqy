//! Nonblocking storage mirror for server-authoritative player state.
//!
//! Gameplay owns the authoritative `PlayerState` in memory. This module only
//! mirrors snapshots to SQLite storage on a best-effort background path;
//! storage failures must not block or reject already-accepted server state
//! changes.

use std::collections::HashMap;

use engine_persist::write_behind::{Batch, WriteBehind, Written};
use xlqy3_shared::models::PlayerState;

/// XLQY's durable snapshots, written behind gameplay by the engine's
/// [`WriteBehind`] (latest snapshot per key, ledger rows in order).
#[derive(Clone)]
pub(crate) struct SnapshotSink(WriteBehind<SnapshotBatch>);

#[derive(Debug, Clone)]
enum SnapshotCommand {
    Player {
        account: String,
        revision_hint: i64,
        player: PlayerState,
        v3_record: Option<(crate::v3_store::V3PlayerRecord, u64)>,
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
        Self(WriteBehind::start(move |batch| {
            mirror_batch(&storage_url, batch)
        }))
    }

    pub(crate) fn snapshot_player(
        &self,
        account: impl Into<String>,
        revision_hint: i64,
        player: &PlayerState,
    ) {
        self.snapshot_player_with_v3(account, revision_hint, player, None);
    }

    pub(crate) fn snapshot_player_with_v3(
        &self,
        account: impl Into<String>,
        revision_hint: i64,
        player: &PlayerState,
        v3_record: Option<(crate::v3_store::V3PlayerRecord, u64)>,
    ) {
        self.0.queue(SnapshotCommand::Player {
            account: account.into(),
            revision_hint,
            player: player.clone(),
            v3_record,
        });
    }

    pub(crate) fn snapshot_guild_registry(
        &self,
        revision_hint: i64,
        registry: &crate::guild::GuildRegistry,
    ) {
        self.0.queue(SnapshotCommand::GuildRegistry {
            revision_hint,
            registry: registry.clone(),
        });
    }

    /// Queue reward ledger rows behind the snapshots already pending.
    pub(crate) fn append_reward_ledger(
        &self,
        entries: Vec<crate::rewards::ledger::RewardLedgerEntry>,
    ) {
        if entries.is_empty() {
            return;
        }
        self.0.queue(SnapshotCommand::RewardLedger(entries));
    }

    /// Call after snapshot producers have stopped. This is an actual storage
    /// completion barrier, not a timer or a check that the pending map is empty.
    pub(crate) async fn flush(&self) -> anyhow::Result<()> {
        self.0.flush().await
    }
}

/// Write one batch; ledger rows that were not written come back for a
/// retry ahead of newer rows.
fn mirror_batch(storage_url: &str, latest: SnapshotBatch) -> Written<SnapshotBatch> {
    let mut first_failure = None;
    let mut unwritten_ledger = Vec::new();
    if !latest.reward_ledger.is_empty() {
        if let Err(error) = crate::db::append_reward_ledger(storage_url, &latest.reward_ledger) {
            tracing::warn!(%error, rows = latest.reward_ledger.len(), "failed to append reward ledger");
            first_failure.get_or_insert_with(|| error.to_string());
            unwritten_ledger = latest.reward_ledger;
        }
    }
    for ((account, _character), (revision_hint, player, v3_record)) in latest.players {
        let v3_ref = v3_record.as_ref().map(|(rec, ts)| (rec, *ts));
        if let Err(error) = crate::db::mirror_player_and_v3_snapshot(
            storage_url,
            &account,
            revision_hint.max(0),
            &player,
            v3_ref,
        ) {
            tracing::warn!(character = %player.name, %error, "failed to mirror player+v3 snapshot");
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
    Written {
        result: first_failure.map_or(Ok(()), Err),
        unwritten: SnapshotBatch {
            reward_ledger: unwritten_ledger,
            ..SnapshotBatch::default()
        },
    }
}

#[derive(Debug, Default)]
struct SnapshotBatch {
    players: HashMap<
        (String, String),
        (i64, PlayerState, Option<(crate::v3_store::V3PlayerRecord, u64)>),
    >,
    guild_registry: Option<(i64, crate::guild::GuildRegistry)>,
    reward_ledger: Vec<crate::rewards::ledger::RewardLedgerEntry>,
}

impl Batch for SnapshotBatch {
    type Item = SnapshotCommand;

    fn is_empty(&self) -> bool {
        self.players.is_empty() && self.guild_registry.is_none() && self.reward_ledger.is_empty()
    }

    /// Unwritten ledger rows go back ahead of anything queued since.
    fn requeue(&mut self, unwritten: Self) {
        let newer = std::mem::replace(&mut self.reward_ledger, unwritten.reward_ledger);
        self.reward_ledger.extend(newer);
    }

    fn absorb(&mut self, command: SnapshotCommand) {
        match command {
            SnapshotCommand::Player {
                account,
                revision_hint,
                player,
                v3_record,
            } => {
                let character = player.name.clone();
                let key = (account, character);
                match self.players.entry(key) {
                    std::collections::hash_map::Entry::Vacant(entry) => {
                        entry.insert((revision_hint, player, v3_record));
                    }
                    std::collections::hash_map::Entry::Occupied(mut entry)
                        if revision_hint >= entry.get().0 =>
                    {
                        let merged_v3 = v3_record.or_else(|| entry.get().2.clone());
                        entry.insert((revision_hint, player, merged_v3));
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
    use super::{Batch, SnapshotBatch, SnapshotCommand, SnapshotSink};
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
            v3_record: None,
        });
        batch.absorb(SnapshotCommand::Player {
            account: "account-a".to_string(),
            revision_hint: 11,
            player: second,
            v3_record: None,
        });
        let mut delayed_stale = PlayerState::default();
        delayed_stale.name = "角色一".to_string();
        delayed_stale.gold = 2;
        batch.absorb(SnapshotCommand::Player {
            account: "account-a".to_string(),
            revision_hint: 10,
            player: delayed_stale,
            v3_record: None,
        });

        assert_eq!(batch.players.len(), 1);
        let (_, player, _) = batch
            .players
            .get(&("account-a".to_string(), "角色一".to_string()))
            .expect("latest player snapshot");
        assert_eq!(player.gold, 99);
    }

    #[tokio::test]
    async fn empty_flush_waits_for_worker_ack_without_a_storage_connection() {
        // Arrange: an empty batch never opens storage, so even an unusable
        // (relative) storage URL acknowledges.
        let sink = SnapshotSink::start("sqlite:relative/flush-test.sqlite3".into());

        // Act
        let result = sink.flush().await;

        // Assert
        assert!(result.is_ok(), "empty flush should acknowledge: {result:?}");
    }

    #[tokio::test]
    async fn flush_rejects_a_failed_durable_mirror() {
        // Arrange: a relative SQLite path is refused, so the write fails. The
        // queued guild snapshot must be attempted before the barrier answers.
        let sink = SnapshotSink::start("sqlite:relative/flush-failure.sqlite3".into());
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
    async fn nonblocking_sink_mirrors_latest_guild_registry_to_storage() {
        // Arrange
        let directory =
            std::env::temp_dir().join(format!("xlqy3-guild-sink-test-{}", uuid::Uuid::new_v4()));
        let storage_url = format!("sqlite://{}", directory.join("save.sqlite3").display());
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

        // Act
        sink.snapshot_guild_registry(0, &first);
        sink.snapshot_guild_registry(1, &latest);
        let flushed = sink.flush().await;

        // Assert
        assert!(flushed.is_ok(), "{flushed:?}");
        let recovered = crate::db::load_guild_registry(&storage_url)
            .expect("background guild snapshot reached storage");
        assert_eq!(recovered.registry.guilds["测试帮"].money, 88_888);
        let _ = std::fs::remove_dir_all(&directory);
    }
}
