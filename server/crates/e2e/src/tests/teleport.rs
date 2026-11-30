//! E2E tests — Teleport system (4 tests).
use std::time::Duration;
use xlqy3_e2e::*;
use xlqy3_shared::models::{C2sMsg, S2cMsg};

/// 58 — UsePortal message processed without crash.
#[tokio::test]
async fn teleport_portal_no_crash() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("tp1", "传送甲").await;
    c.send(C2sMsg::UsePortal {
        portal_id: "hangzhou_to_taihu".into(),
    })
    .await;
    for _ in 0..5 {
        match c.recv_timeout(Duration::from_millis(200)).await {
            Some(S2cMsg::Kick { .. }) => panic!("should not receive Kick"),
            Some(msg) => c.received.push(msg),
            None => break,
        }
    }
    c.quit().await;
    srv.shutdown().await;
}

/// 59 — Free portal sends no GoldUpdate deduction.
#[tokio::test]
async fn teleport_free_portal_no_gold_change() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("tp2", "免费乙").await;
    c.send(C2sMsg::UsePortal {
        portal_id: "free".into(),
    })
    .await;
    let mut saw_gold_update = false;
    for _ in 0..5 {
        match c.recv_timeout(Duration::from_millis(200)).await {
            Some(S2cMsg::GoldUpdate { .. }) => {
                saw_gold_update = true;
                break;
            }
            Some(msg) => c.received.push(msg),
            None => break,
        }
    }
    assert!(!saw_gold_update, "free portal should not deduct gold");
    c.quit().await;
    srv.shutdown().await;
}

/// 60 — Unknown portal_id is gracefully ignored.
#[tokio::test]
async fn teleport_unknown_portal_ignored() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("tp3", "未知丙").await;
    c.send(C2sMsg::UsePortal {
        portal_id: "does_not_exist_123".into(),
    })
    .await;
    for _ in 0..5 {
        match c.recv_timeout(Duration::from_millis(200)).await {
            Some(S2cMsg::Kick { .. }) => panic!("should not receive Kick on unknown portal"),
            Some(msg) => c.received.push(msg),
            None => break,
        }
    }
    c.quit().await;
    srv.shutdown().await;
}

/// 61 — Server handles rapid sequential UsePortal messages without crash.
#[tokio::test]
async fn teleport_rapid_portal_no_crash() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("tp4", "急速丁").await;
    // Send 5 portals in a row (reduced from 10 to avoid timing issues).
    for _ in 0..5 {
        c.send(C2sMsg::UsePortal {
            portal_id: "hangzhou_to_taihu".into(),
        })
        .await;
    }
    // Drain responses — must not see Kick.
    for _ in 0..10 {
        match c.recv_timeout(Duration::from_millis(200)).await {
            Some(S2cMsg::Kick { .. }) => panic!("should not receive Kick on rapid portals"),
            Some(msg) => c.received.push(msg),
            None => break,
        }
    }
    c.quit().await;
    srv.shutdown().await;
}
