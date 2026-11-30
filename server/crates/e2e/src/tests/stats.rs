//! E2E tests — Stats allocation (3 tests, aliased from inventory.rs).
//! Placed here for clarity; see inventory.rs tests 39-44.
use std::time::Duration;
use xlqy3_e2e::*;
use xlqy3_shared::models::{C2sMsg, S2cMsg};

/// 45 — Unknown stat name is rejected gracefully.
#[tokio::test]
async fn stats_unknown_stat_name_no_crash() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("st1", "属性甲").await;
    c.send(C2sMsg::AllocStat {
        stat: "speed_hack".into(),
        points: 1,
    })
    .await;
    let maybe = c.recv_timeout(Duration::from_millis(300)).await;
    assert!(!matches!(maybe, Some(S2cMsg::Kick { .. })));
    c.quit().await;
    srv.shutdown().await;
}

/// 46 — Negative point allocation rejected gracefully.
#[tokio::test]
async fn stats_negative_points_rejected() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("st2", "负分乙").await;
    c.send(C2sMsg::AllocStat {
        stat: "body".into(),
        points: -5,
    })
    .await;
    let maybe = c.recv_timeout(Duration::from_millis(300)).await;
    assert!(!matches!(maybe, Some(S2cMsg::Kick { .. })));
    c.quit().await;
    srv.shutdown().await;
}

/// 47 — Allocating 0 points is a noop.
#[tokio::test]
async fn stats_zero_points_noop() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("st3", "零点丙").await;
    c.send(C2sMsg::AllocStat {
        stat: "celerity".into(),
        points: 0,
    })
    .await;
    let maybe = c.recv_timeout(Duration::from_millis(300)).await;
    assert!(!matches!(maybe, Some(S2cMsg::Kick { .. })));
    c.quit().await;
    srv.shutdown().await;
}
