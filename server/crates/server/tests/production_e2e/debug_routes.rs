//! Debug-only HTTP controls of a real production server (`test-world-harness`).

use super::support::{ProductionServer, TestWorldCredentials};
use anyhow::Result;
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
