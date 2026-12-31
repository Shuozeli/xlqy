//! Checkpoint saves (`session::checkpoint`, the Android 单机版's save when
//! the app goes to the background) over the shipped desktop-local transport:
//! a live session writes its disconnect image and stays in the game, and its
//! later disconnect save still commits on top of the checkpoint.

use super::loop_hooks_ws_tests::{player, world, DesktopServer};
use std::time::Duration;

#[tokio::test]
async fn a_checkpoint_saves_a_live_session_that_stays_in_the_game() {
    // Arrange
    let server = DesktopServer::start(world()).await.unwrap();
    server.world.save_to(&server.storage_url);
    let hero = player("存档检查");
    let ws = server
        .login_as("checkpoint-live", &hero, Default::default())
        .await
        .unwrap();
    let before = crate::db::load_player_record(&server.storage_url, "checkpoint-live", &hero.name)
        .unwrap()
        .unwrap()
        .revision;

    // Act
    let saved =
        crate::session::checkpoint::checkpoint_all(&server.world, Duration::from_secs(5)).await;

    // Assert
    assert_eq!(saved.unwrap(), 1);
    let after = crate::db::load_player_record(&server.storage_url, "checkpoint-live", &hero.name)
        .unwrap()
        .unwrap();
    assert!(after.revision > before, "{} > {before}", after.revision);
    assert_eq!(
        (after.player.map.as_str(), after.player.x, after.player.y),
        (hero.map.as_str(), hero.x, hero.y)
    );
    assert!(server
        .world
        .lease()
        .await
        .owners
        .linked
        .contains_key(&hero.name));
    drop(ws);
    server.wait_offline(&hero.name).await.unwrap();
    server.stop().await.unwrap();
}

#[tokio::test]
async fn the_disconnect_save_after_a_checkpoint_still_commits() {
    // Arrange
    let server = DesktopServer::start(world()).await.unwrap();
    server.world.save_to(&server.storage_url);
    let hero = player("存档离线");
    let mut ws = server
        .login_as("checkpoint-leave", &hero, Default::default())
        .await
        .unwrap();
    crate::session::checkpoint::checkpoint_all(&server.world, Duration::from_secs(5))
        .await
        .unwrap();
    let checkpoint =
        crate::db::load_player_record(&server.storage_url, "checkpoint-leave", &hero.name)
            .unwrap()
            .unwrap()
            .revision;

    // Act
    ws.close(None).await.unwrap();
    drop(ws);
    server.wait_offline(&hero.name).await.unwrap();
    let left = crate::db::load_player_record(&server.storage_url, "checkpoint-leave", &hero.name)
        .unwrap()
        .unwrap()
        .revision;
    let stopped = server.stop().await;

    // Assert: the desktop drain fails a stop whose session did not save.
    assert!(left > checkpoint, "{left} > {checkpoint}");
    assert!(stopped.is_ok(), "{stopped:?}");
}

#[tokio::test]
async fn a_checkpoint_without_sessions_saves_nothing() {
    // Arrange
    let server = DesktopServer::start(world()).await.unwrap();
    server.world.save_to(&server.storage_url);

    // Act
    let saved =
        crate::session::checkpoint::checkpoint_all(&server.world, Duration::from_secs(5)).await;

    // Assert
    assert_eq!(saved.unwrap(), 0);
    server.stop().await.unwrap();
}
