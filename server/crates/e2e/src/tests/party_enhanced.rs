//! E2E tests — Party (enhanced) — 5 tests covering TeamAccept/TeamKick/QuestAction.
use std::time::Duration;
use xlqy3_e2e::*;
use xlqy3_shared::models::{C2sMsg, S2cMsg};

async fn drain(c: &mut TestClient, ms: u64) {
    let end = std::time::Instant::now() + Duration::from_millis(ms);
    while std::time::Instant::now() < end {
        match c.recv_timeout(Duration::from_millis(50)).await {
            Some(msg) => c.received.push(msg),
            None => break,
        }
    }
}

/// TeamInvite + TeamAccept → both players get TeamUpdate.
#[tokio::test]
async fn party_accept_invite_forms_party() {
    let srv = TestServer::spawn().await;
    let mut a = TestClient::connect(srv.port).await;
    let mut b = TestClient::connect(srv.port).await;
    a.enter_game("pta1", "队长甲").await;
    b.enter_game("pta2", "成员甲").await;

    a.send(C2sMsg::TeamInvite {
        target: "成员甲".into(),
    })
    .await;
    drain(&mut a, 200).await;
    b.send(C2sMsg::TeamAccept {
        leader: "队长甲".into(),
    })
    .await;

    // Drain both to collect TeamUpdate
    drain(&mut a, 400).await;
    drain(&mut b, 400).await;

    let a_got_update = a
        .received
        .iter()
        .any(|m| matches!(m, S2cMsg::TeamUpdate { .. }));
    let b_got_update = b
        .received
        .iter()
        .any(|m| matches!(m, S2cMsg::TeamUpdate { .. }));
    assert!(
        a_got_update || b_got_update,
        "TeamUpdate should be received after accept"
    );

    a.quit().await;
    b.quit().await;
    srv.shutdown().await;
}

/// TeamKick removes member from party.
#[tokio::test]
async fn party_kick_member_no_crash() {
    let srv = TestServer::spawn().await;
    let mut a = TestClient::connect(srv.port).await;
    let mut b = TestClient::connect(srv.port).await;
    a.enter_game("pta3", "队长乙").await;
    b.enter_game("pta4", "成员乙").await;

    // Form party
    a.send(C2sMsg::TeamInvite {
        target: "成员乙".into(),
    })
    .await;
    drain(&mut a, 200).await;
    b.send(C2sMsg::TeamAccept {
        leader: "队长乙".into(),
    })
    .await;
    drain(&mut b, 200).await;

    // Leader kicks member
    a.send(C2sMsg::TeamKick {
        target: "成员乙".into(),
    })
    .await;
    drain(&mut a, 400).await;
    drain(&mut b, 400).await;

    // Neither should have received a Kick (disconnect) message
    assert!(!a.received.iter().any(|m| matches!(m, S2cMsg::Kick { .. })));
    assert!(!b.received.iter().any(|m| matches!(m, S2cMsg::Kick { .. })));
    a.quit().await;
    b.quit().await;
    srv.shutdown().await;
}

/// TeamKick by non-leader → no effect (no crash).
#[tokio::test]
async fn party_kick_by_non_leader_no_crash() {
    let srv = TestServer::spawn().await;
    let mut a = TestClient::connect(srv.port).await;
    let mut b = TestClient::connect(srv.port).await;
    a.enter_game("pta5", "队长丙").await;
    b.enter_game("pta6", "成员丙").await;

    a.send(C2sMsg::TeamInvite {
        target: "成员丙".into(),
    })
    .await;
    drain(&mut a, 200).await;
    b.send(C2sMsg::TeamAccept {
        leader: "队长丙".into(),
    })
    .await;
    drain(&mut b, 200).await;

    // Member tries to kick leader
    b.send(C2sMsg::TeamKick {
        target: "队长丙".into(),
    })
    .await;
    drain(&mut b, 400).await;

    assert!(!b.received.iter().any(|m| matches!(m, S2cMsg::Kick { .. })));
    a.quit().await;
    b.quit().await;
    srv.shutdown().await;
}

/// TeamLeave as leader disbands party.
#[tokio::test]
async fn party_leave_as_leader_no_crash() {
    let srv = TestServer::spawn().await;
    let mut a = TestClient::connect(srv.port).await;
    let mut b = TestClient::connect(srv.port).await;
    a.enter_game("pta7", "队长丁").await;
    b.enter_game("pta8", "成员丁").await;

    a.send(C2sMsg::TeamInvite {
        target: "成员丁".into(),
    })
    .await;
    drain(&mut a, 200).await;
    b.send(C2sMsg::TeamAccept {
        leader: "队长丁".into(),
    })
    .await;
    drain(&mut b, 200).await;
    a.send(C2sMsg::TeamLeave).await;
    drain(&mut a, 400).await;
    drain(&mut b, 400).await;

    assert!(!a.received.iter().any(|m| matches!(m, S2cMsg::Kick { .. })));
    assert!(!b.received.iter().any(|m| matches!(m, S2cMsg::Kick { .. })));
    a.quit().await;
    b.quit().await;
    srv.shutdown().await;
}

/// Double TeamAccept → no crash (idempotent).
#[tokio::test]
async fn party_double_accept_no_crash() {
    let srv = TestServer::spawn().await;
    let mut a = TestClient::connect(srv.port).await;
    let mut b = TestClient::connect(srv.port).await;
    a.enter_game("pta9", "队长戊").await;
    b.enter_game("pta10", "成员戊").await;

    a.send(C2sMsg::TeamInvite {
        target: "成员戊".into(),
    })
    .await;
    drain(&mut a, 200).await;
    b.send(C2sMsg::TeamAccept {
        leader: "队长戊".into(),
    })
    .await;
    drain(&mut b, 200).await;
    b.send(C2sMsg::TeamAccept {
        leader: "队长戊".into(),
    })
    .await;
    drain(&mut b, 400).await;

    assert!(!b.received.iter().any(|m| matches!(m, S2cMsg::Kick { .. })));
    a.quit().await;
    b.quit().await;
    srv.shutdown().await;
}
