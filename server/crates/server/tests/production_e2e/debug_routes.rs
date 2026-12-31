//! Debug-only HTTP controls of a real production server (`test-world-harness`).

use super::support::{ProductionServer, TestWorldCredentials};
use anyhow::{ensure, Context, Result};
use std::time::Duration;
use xlqy3_shared::models::S2cMsg;

const WORLD: &str =
    include_str!("../../../test-world/tests/fixtures/ambassador-dialogue.world.json");

/// The dialogue showcase installs a script alias in the game data, which the
/// world can only change while nothing else holds that data. A logged-in
/// connection must not keep its own reference to it for the whole session:
/// it did, and the route answered 409 Conflict whenever anyone was online
/// (the monster siege browser E2E).
#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_debug_dialogue_showcase_places_an_npc_while_a_player_is_online() -> Result<()> {
    // Arrange
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("showcase-password"))
            .await?;
    let mut client = server.login("ambassador-player").await?;
    client
        .receive_until(|message| matches!(message, S2cMsg::TaskSnapshot { .. }))
        .await?;

    // Act
    let placed = server
        .debug_dialogue_showcase("杭州城", "杭州城", "幽冥鬼王分身", 9664, 11248)
        .await;

    // Assert
    placed?;
    client
        .receive_until(
            |message| matches!(message, S2cMsg::NpcSpawned { npc } if npc.name == "幽冥鬼王分身"),
        )
        .await?;
    Ok(())
}

/// Maps load with their first player. A scene arranged before that login must
/// still be there: the login used to throw it away, and the daily_loop browser
/// tests waited for their giver in vain.
#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn production_debug_showcases_before_the_first_login_stay() -> Result<()> {
    // Arrange
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("showcase-password"))
            .await?;

    // Act
    server
        .debug_dialogue_showcase("江陵府", "杭州城", "钟步修", 9664, 11248)
        .await?;
    server
        .debug_combat_showcase("杭州城", "赤血蝶", 9664 + 392, 11248)
        .await?;
    let mut client = server.login("ambassador-player").await?;

    // Assert
    let frames = client
        .receive_raw_frames_for(Duration::from_secs(2))
        .await?;
    let snapshot = frames
        .iter()
        .map(|(_, frame)| String::from_utf8_lossy(frame))
        .find(|frame| frame.contains("npc-spawn/debug-dialogue-showcase/钟步修"));
    let snapshot = snapshot.context("the login does not show the arranged giver")?;
    ensure!(
        snapshot.contains("npc-spawn/debug-combat-showcase/赤血蝶/000"),
        "the login does not show the arranged monster"
    );
    server.shutdown().await
}
