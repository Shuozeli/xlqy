//! What a client hears about its 仙侣助手 over the production connection: the
//! whole status at a start, a stop, 刷新, 重置 and after a reconnect, and not
//! ten times a second in between.

use super::support::{ProductionClient, ProductionServer, TestWorldCredentials};
use anyhow::{ensure, Result};
use std::time::Duration;
use xlqy3_shared::models::*;

const WORLD: &str = include_str!("../../../test-world/tests/fixtures/sit-recovery.world.json");
const PLAYER: &str = "sit-recovery-player";

/// The status that a client shows, put together from both messages.
#[derive(Debug, Clone, Default)]
struct Shown {
    run_id: u64,
    revision: u64,
    config_revision: u64,
    phase: AssistantRuntimePhase,
    reason: AssistantRuntimeStopReason,
    statistics: AssistantStatistics,
    snapshots: usize,
}

impl Shown {
    fn hear(&mut self, message: S2cMsg) {
        match message {
            S2cMsg::AssistantSnapshot {
                run_id,
                runtime_revision,
                config_revision,
                phase,
                reason,
                statistics,
                ..
            } => {
                self.snapshots += 1;
                self.statistics = statistics;
                (self.run_id, self.revision) = (run_id, runtime_revision);
                self.config_revision = config_revision;
                (self.phase, self.reason) = (phase, reason);
            }
            S2cMsg::AssistantStateChanged {
                run_id,
                runtime_revision,
                config_revision,
                phase,
                reason,
                ..
            } => {
                (self.run_id, self.revision) = (run_id, runtime_revision);
                self.config_revision = config_revision;
                (self.phase, self.reason) = (phase, reason);
            }
            _ => {}
        }
    }

    /// Everything that comes until the client shows what `wanted` asks for.
    async fn until(
        &mut self,
        client: &mut ProductionClient,
        wanted: impl Fn(&Self) -> bool,
    ) -> Result<Self> {
        let wait = Duration::from_secs(3);
        client
            .receive_until_with_timeout(wait, |message| {
                self.hear(message.clone());
                wanted(self)
            })
            .await?;
        Ok(self.clone())
    }

    /// Everything that comes in `time`.
    async fn listen(&mut self, client: &mut ProductionClient, time: Duration) {
        let _ = client
            .receive_until_with_timeout(time, |message| {
                self.hear(message.clone());
                false
            })
            .await;
    }
}

#[tokio::test]
async fn production_assistant_status_is_true_after_every_order_and_a_reconnect() -> Result<()> {
    // Arrange
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let mut client = server.login(PLAYER).await?;
    let mut shown = Shown::default();
    let idle = shown
        .until(&mut client, |shown| shown.snapshots > 0)
        .await?;

    // Act
    client
        .send(C2sMsg::AssistantStart {
            client_request_id: 1,
            expected_runtime_revision: idle.revision,
            expected_config_revision: idle.config_revision,
        })
        .await?;
    let started = shown
        .until(&mut client, |shown| {
            shown.phase != AssistantRuntimePhase::Idle
        })
        .await?;
    shown.listen(&mut client, Duration::from_secs(4)).await;
    let working = shown.clone();
    client
        .send(C2sMsg::AssistantStatisticsRefresh {
            client_request_id: 2,
            run_id: shown.run_id,
            expected_runtime_revision: shown.revision,
        })
        .await?;
    let refreshed = shown
        .until(&mut client, |shown| {
            shown.statistics.sequence > working.statistics.sequence
        })
        .await?;
    client
        .send(C2sMsg::AssistantStatisticsClear {
            client_request_id: 3,
            run_id: shown.run_id,
            expected_runtime_revision: shown.revision,
            expected_statistics_sequence: shown.statistics.sequence,
        })
        .await?;
    let cleared = shown
        .until(&mut client, |shown| {
            shown.statistics.sequence > refreshed.statistics.sequence
        })
        .await?;
    client
        .send(C2sMsg::AssistantStop {
            client_request_id: 4,
            run_id: shown.run_id,
            expected_runtime_revision: shown.revision,
        })
        .await?;
    let stopped = shown
        .until(&mut client, |shown| {
            shown.phase == AssistantRuntimePhase::Idle
        })
        .await?;
    drop(client);
    let mut client = server.login(PLAYER).await?;
    let mut fresh = Shown::default();
    let again = fresh
        .until(&mut client, |shown| shown.snapshots > 0)
        .await?;
    server.shutdown().await?;

    // Assert
    ensure!(started.run_id > 0, "{started:?}");
    let repeated = working.snapshots - started.snapshots;
    ensure!(repeated <= 3, "{repeated} whole statuses in four seconds");
    ensure!(refreshed.statistics.running_ms > 0, "{refreshed:?}");
    ensure!(cleared.statistics.running_ms == 0, "{cleared:?}");
    ensure!(
        stopped.reason == AssistantRuntimeStopReason::UserRequested,
        "{stopped:?}"
    );
    ensure!(again.phase == AssistantRuntimePhase::Idle, "{again:?}");
    ensure!(
        again.statistics.kills == stopped.statistics.kills,
        "{again:?}"
    );
    Ok(())
}
