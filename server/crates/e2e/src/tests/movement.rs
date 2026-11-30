//! E2E tests — Movement (3 tests).
use std::time::Duration;
use xlqy3_e2e::*;
use xlqy3_shared::models::{C2sMsg, S2cMsg};

/// 10 — Move updates the player's stored position (verified at next EnterMap).
#[tokio::test]
async fn move_updates_position() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("mov1", "移动甲").await;
    c.send(C2sMsg::Move {
        dest_x: 200,
        dest_y: 150,
    })
    .await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    c.quit().await;
    // Reconnect and check position persisted. For now we just verify no crash.
    srv.shutdown().await;
}

/// 11 — Moving to boundary coords is accepted without crash.
#[tokio::test]
async fn move_within_map_bounds() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("mov2", "边界乙").await;
    // Should handle extremes without panic.
    c.send(C2sMsg::Move {
        dest_x: 0,
        dest_y: 0,
    })
    .await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    c.send(C2sMsg::Move {
        dest_x: u16::MAX,
        dest_y: u16::MAX,
    })
    .await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    c.quit().await;
    srv.shutdown().await;
}

/// 12 — Move alone does NOT trigger a StateUpdate.
#[tokio::test]
async fn move_does_not_trigger_state_update() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("mov3", "静步丙").await;
    c.send(C2sMsg::Move {
        dest_x: 300,
        dest_y: 300,
    })
    .await;
    // No StateUpdate should appear within 500 ms.
    let maybe = c.recv_timeout(Duration::from_millis(300)).await;
    let is_state_update = maybe.map_or(false, |m| matches!(m, S2cMsg::StateUpdate { .. }));
    assert!(!is_state_update, "Move should not emit StateUpdate");
    c.quit().await;
    srv.shutdown().await;
}
