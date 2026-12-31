//! What is saved when a session ends, and a save that fails while people
//! play, over a real socket.

use std::time::Duration;

use xlqy3_shared::encode::decode_s2c;
use xlqy3_shared::models::S2cMsg;

use super::loop_hooks_ws_tests::{next_frame, player, world, DesktopServer, Ws};

const NAME: &str = "存档甲";

/// Why the server ends the connection, or `None` if it just does.
async fn farewell(ws: &mut Ws) -> Option<String> {
    while let Ok(Ok(packet)) = tokio::time::timeout(Duration::from_secs(5), next_frame(ws)).await {
        let mut rest = packet.as_slice();
        while let Some(prefix) = rest.first_chunk::<4>() {
            let (message, after) = rest.split_at(4 + u32::from_le_bytes(*prefix) as usize);
            if let Ok(S2cMsg::Kick { reason }) = decode_s2c(message) {
                return Some(reason);
            }
            rest = after;
        }
    }
    None
}

#[tokio::test]
async fn whoever_plays_when_a_save_fails_is_told_and_disconnected() {
    // Arrange: somebody plays, then storage takes no characters any more.
    let server = DesktopServer::start(world()).await.unwrap();
    server.world.save_to(&server.storage_url);
    let mut ws = server
        .login_as("stuck", &player(NAME), Default::default())
        .await
        .unwrap();
    server.world.saves_written().await.unwrap();
    let before = crate::db::load_player(&server.storage_url, "stuck", NAME).unwrap();
    let file = server.storage_url.strip_prefix("sqlite://").unwrap();
    let other = rusqlite::Connection::open(file).unwrap();
    other
        .execute_batch(
            "CREATE TRIGGER refuse BEFORE UPDATE ON characters
             BEGIN SELECT RAISE(ABORT, 'refused'); END;",
        )
        .unwrap();

    // Act: a save, and what the runtime does when it fails.
    {
        let mut world = server.world.open();
        world.online.get_mut(NAME).unwrap().gold = 4_321;
        let rows = world.changed_rows(NAME).unwrap();
        world.save_characters(vec![rows]);
    }
    let saved = server.world.saves_written().await;
    server.world.open().hang_up_without_saves();
    let reason = farewell(&mut ws).await;
    server.wait_offline(NAME).await.unwrap();

    // Assert
    assert!(saved.is_err());
    assert!(
        reason
            .as_deref()
            .is_some_and(|said| said.contains("存盘出错")),
        "{reason:?}"
    );
    let after = crate::db::load_player(&server.storage_url, "stuck", NAME).unwrap();
    assert_eq!(after.unwrap().gold, before.unwrap().gold);
}

#[tokio::test]
async fn a_session_that_ends_saves_what_others_changed_since_its_last_turn() {
    // Arrange
    let server = DesktopServer::start(world()).await.unwrap();
    server.world.save_to(&server.storage_url);
    let ws = server
        .login_as("stuck", &player(NAME), Default::default())
        .await
        .unwrap();

    // Act: somebody pays the character, whose session has no turn any more.
    server.world.open().online.get_mut(NAME).unwrap().gold = 4_321;
    drop(ws);
    server.wait_offline(NAME).await.unwrap();
    server.world.saves_written().await.unwrap();

    // Assert
    let stored = crate::db::load_player(&server.storage_url, "stuck", NAME).unwrap();
    assert_eq!(stored.unwrap().gold, 4_321);
}
