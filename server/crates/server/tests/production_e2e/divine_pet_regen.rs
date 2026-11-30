//! 神兽自动回血 over the production FlatBuffers WebSocket (owner request
//! 2026-11-26, design §10 decision 38): a wounded summoned 神兽 雪刃虎
//! (class 4, the starter pet's class) gains exactly 200 life per second in
//! the `NpcChanged` frames the HUD reads, while the same pet at class 3
//! (仙兽) does not change.

use super::support::{ProductionClient, ProductionServer, TestWorldCredentials};
use anyhow::{ensure, Result};
use std::time::Duration;
use xlqy3_shared::models::S2cMsg;

const WORLD: &str = include_str!("../../../test-world/tests/fixtures/divine-pet-regen.world.json");
const DIVINE_OWNER: &str = "神兽回血甲";
const IMMORTAL_OWNER: &str = "仙兽回血乙";
const START_LIFE: i32 = 1_000;
const REGEN: i32 = 200;

/// Every life of `owner`'s pet seen in spawn/change frames during `window`.
async fn pet_life_samples(
    client: &mut ProductionClient,
    owner: &str,
    window: Duration,
) -> Result<Vec<i32>> {
    let spawn_id = format!("pet/{owner}");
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
        match message? {
            S2cMsg::NpcSpawned { npc } | S2cMsg::NpcChanged { npc } if npc.spawn_id == spawn_id => {
                lives.push(npc.hp);
            }
            _ => {}
        }
    }
}

#[tokio::test]
async fn production_divine_pet_regenerates_two_hundred_life_per_second_on_the_wire() -> Result<()> {
    // Arrange: both pets start at 1000 life, far below their maximum.
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let mut divine = server.login("divine-pet-regen-player").await?;

    // Act
    let lives = pet_life_samples(&mut divine, DIVINE_OWNER, Duration::from_secs(6)).await?;

    // Assert: strictly +200 per frame from 1000, at least four seconds.
    server.shutdown().await?;
    let steps: Vec<i32> = lives.windows(2).map(|pair| pair[1] - pair[0]).collect();
    ensure!(
        lives.iter().all(|life| *life >= START_LIFE),
        "divine pet life went below its start: {lives:?}"
    );
    ensure!(
        lives.iter().filter(|life| **life > START_LIFE).count() >= 4
            && steps.iter().all(|step| *step == 0 || *step == REGEN)
            && lives.iter().all(|life| (life - START_LIFE) % REGEN == 0),
        "divine pet life over 6 s: {lives:?} (steps {steps:?})"
    );
    Ok(())
}

#[tokio::test]
async fn production_non_divine_pet_does_not_regenerate_on_the_wire() -> Result<()> {
    // Arrange
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let mut immortal = server.login("immortal-pet-regen-player").await?;

    // Act
    let lives = pet_life_samples(&mut immortal, IMMORTAL_OWNER, Duration::from_secs(4)).await?;

    // Assert
    server.shutdown().await?;
    ensure!(
        lives.iter().all(|life| *life == START_LIFE),
        "class-3 pet life changed: {lives:?}"
    );
    Ok(())
}
