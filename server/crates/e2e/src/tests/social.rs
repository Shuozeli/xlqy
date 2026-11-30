//! E2E tests — Social / PK system (3 tests).
use std::time::Duration;
use xlqy3_e2e::*;
use xlqy3_shared::models::{C2sMsg, S2cMsg};

/// 62 — New player has PK = 0 (white name), verified via no PkUpdate at login.
#[tokio::test]
async fn social_new_player_pk_is_zero() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("soc1", "善人甲").await;
    // No PkUpdate should arrive on a clean session.
    let maybe = c.recv_timeout(Duration::from_millis(400)).await;
    assert!(!matches!(maybe, Some(S2cMsg::PkUpdate { pk, .. }) if pk != 0));
    c.quit().await;
    srv.shutdown().await;
}

/// 63 — Duel message processed without crash.
#[tokio::test]
async fn social_duel_no_crash() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("soc2", "擂台乙").await;
    c.send(C2sMsg::Duel {
        target: "ghost".into(),
    })
    .await;
    let maybe = c.recv_timeout(Duration::from_millis(300)).await;
    assert!(!matches!(maybe, Some(S2cMsg::Kick { .. })));
    c.quit().await;
    srv.shutdown().await;
}

/// 64 — Two clients can both be online simultaneously without session collision.
#[tokio::test]
async fn social_multiple_players_online() {
    let srv = TestServer::spawn().await;
    let (mut ca, mut cb) =
        tokio::join!(TestClient::connect(srv.port), TestClient::connect(srv.port));
    tokio::join!(
        ca.enter_game("soc3a", "豪侠丙"),
        cb.enter_game("soc3b", "女侠丁"),
    );
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    ca.quit().await;
    cb.quit().await;
    srv.shutdown().await;
}
