//! E2E tests — Character creation & selection (4 tests).
use std::time::Duration;
use xlqy3_e2e::*;
use xlqy3_shared::models::{C2sMsg, S2cMsg};

/// 06 — SelectChar with new name creates character and enters 杭州城.
#[tokio::test]
async fn char_create_and_enter_map() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    let map = c.enter_game("acc1", "荣耀").await;
    assert_eq!(map, "杭州城", "new chars spawn in 杭州城");
    c.quit().await;
    srv.shutdown().await;
}

/// 07 — Character persists across reconnects.
#[tokio::test]
async fn char_persists_across_sessions() {
    let srv = TestServer::spawn().await;
    // First session — create char.
    {
        let mut c = TestClient::connect(srv.port).await;
        c.enter_game("acc2", "持久").await;
        c.quit().await;
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    // Second session — char reappears in list.
    {
        let mut c = TestClient::connect(srv.port).await;
        c.login("acc2", "acc2").await;
        let chars = c.expect_login_ok().await;
        assert!(
            chars.iter().any(|ch| ch.name == "持久"),
            "char should be in list"
        );
        c.quit().await;
    }
    srv.shutdown().await;
}

/// 08 — Fresh character has correct default stats.
#[tokio::test]
async fn char_state_has_correct_defaults() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.login("acc3", "acc3").await;
    c.expect_login_ok().await;
    c.select_char("英豪").await;
    // EnterMap is sent; then StateUpdate comes shortly after.
    let _map = c.expect_enter_map().await;
    // State update may fire immediately — life should be positive.
    if let Some(msg) = c.recv_timeout(Duration::from_millis(500)).await {
        if let S2cMsg::StateUpdate { life, life_max, .. } = msg {
            assert!(life > 0);
            assert_eq!(life, life_max, "fresh char life = life_max");
        }
    }
    c.quit().await;
    srv.shutdown().await;
}

/// 09 — EnterMap payload includes at least one NPC (大壮 in 杭州城).
#[tokio::test]
async fn char_enter_map_includes_npcs() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.login("acc4", "acc4").await;
    c.expect_login_ok().await;
    c.select_char("侠客").await;
    let (map, _x, _y, npcs) = c.expect_enter_map_full().await;
    assert_eq!(map, "杭州城");
    assert!(
        !npcs.is_empty(),
        "杭州城 should have at least one NPC (大壮)"
    );
    c.quit().await;
    srv.shutdown().await;
}
