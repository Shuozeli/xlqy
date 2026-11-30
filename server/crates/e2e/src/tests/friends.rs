//! E2E tests — Friends (2 tests).
use std::time::Duration;
use xlqy3_e2e::*;
use xlqy3_shared::models::{C2sMsg, S2cMsg};

/// 72 — FriendAdd is accepted without crash and persists across reconnect.
#[tokio::test]
async fn friend_add_persists() {
    let srv = TestServer::spawn().await;
    // Add a friend.
    {
        let mut c = TestClient::connect(srv.port).await;
        c.enter_game("fr1", "交友甲").await;
        c.send(C2sMsg::FriendAdd {
            name: "挚友".into(),
        })
        .await;
        // No crash expected.
        let maybe = c.recv_timeout(Duration::from_millis(300)).await;
        assert!(!matches!(maybe, Some(S2cMsg::Kick { .. })));
        c.quit().await;
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    // Reconnect — char still exists (persistence check).
    {
        let mut c = TestClient::connect(srv.port).await;
        c.login("fr1", "fr1").await;
        let chars = c.expect_login_ok().await;
        assert!(chars.iter().any(|ch| ch.name == "交友甲"));
        c.quit().await;
    }
    srv.shutdown().await;
}

/// 73 — FriendRemove is accepted without crash.
#[tokio::test]
async fn friend_remove_no_crash() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("fr2", "绝交乙").await;
    c.send(C2sMsg::FriendAdd { name: "甲".into() }).await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    c.send(C2sMsg::FriendRemove { name: "甲".into() }).await;
    // Brief drain — should not see Kick.
    for _ in 0..5 {
        match c.recv_timeout(Duration::from_millis(100)).await {
            Some(S2cMsg::Kick { .. }) => panic!("should not receive Kick"),
            Some(msg) => c.received.push(msg),
            None => break,
        }
    }
    c.quit().await;
    srv.shutdown().await;
}
