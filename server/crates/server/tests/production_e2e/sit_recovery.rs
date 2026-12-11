//! 打坐 recovery over the production FlatBuffers WebSocket: a wounded
//! character sits and the owner-visible StateUpdate life rises each second
//! by 2% of its maximum (`effects::sitting_recovery_rate`; the source rate
//! was `m_Body / 5`, GameServer GameMain.cpp SpcOnTimer `NPC_SIT`).

use super::support::{ProductionClient, ProductionServer, TestWorldCredentials};
use anyhow::{anyhow, ensure, Result};
use std::time::Duration;
use xlqy3_shared::models::{C2sMsg, S2cMsg};

const WORLD: &str = include_str!("../../../test-world/tests/fixtures/sit-recovery.world.json");

/// Every owner StateUpdate life seen during `window`.
async fn life_samples(client: &mut ProductionClient, window: Duration) -> Result<Vec<i32>> {
    let deadline = tokio::time::Instant::now() + window;
    let mut lives = Vec::new();
    loop {
        let now = tokio::time::Instant::now();
        if now >= deadline {
            return Ok(lives);
        }
        let Ok(message) = tokio::time::timeout(deadline - now, client.receive()).await else {
            return Ok(lives);
        };
        if let S2cMsg::StateUpdate { life, .. } = message? {
            lives.push(life);
        }
    }
}

#[tokio::test]
async fn production_sitting_character_recovers_two_percent_life_per_second() -> Result<()> {
    // Arrange: 760 life max gives 15 life per second while sitting.
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let mut client = server.login("sit-recovery-player").await?;
    let standing = life_samples(&mut client, Duration::from_secs(2)).await?;
    let start = *standing
        .last()
        .ok_or_else(|| anyhow!("no StateUpdate after login"))?;

    // Act
    client.send(C2sMsg::Sit).await?;
    let sitting = life_samples(&mut client, Duration::from_secs(6)).await?;

    // Assert: exactly +15 per tick, at least five ticks in 6 s.
    server.shutdown().await?;
    let steps: Vec<i32> = std::iter::once(start)
        .chain(sitting.iter().copied())
        .collect::<Vec<_>>()
        .windows(2)
        .map(|pair| pair[1] - pair[0])
        .collect();
    ensure!(
        steps.len() >= 5 && steps.iter().all(|step| *step == 15),
        "sitting life from {start}: {sitting:?} (steps {steps:?})"
    );
    Ok(())
}
