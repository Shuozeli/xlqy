//! E2E tests — Party system (5 tests).
use std::time::Duration;
use xlqy3_e2e::*;
use xlqy3_shared::models::{C2sMsg, S2cMsg};

/// Helper: drain messages into received for ms milliseconds.
async fn drain(c: &mut TestClient, ms: u64) {
    let end = std::time::Instant::now() + Duration::from_millis(ms);
    while std::time::Instant::now() < end {
        match c.recv_timeout(Duration::from_millis(50)).await {
            Some(msg) => c.received.push(msg),
            None => break,
        }
    }
}

/// 65 — TeamInvite + TeamAccept: server does not crash; TeamUpdate may arrive.
#[tokio::test]
async fn party_invite_and_accept() {
    let srv = TestServer::spawn().await;
    let mut ca = TestClient::connect(srv.port).await;
    let mut cb = TestClient::connect(srv.port).await;
    tokio::join!(
        ca.enter_game("pty1a", "队长甲"),
        cb.enter_game("pty1b", "队员乙"),
    );

    ca.send(C2sMsg::TeamInvite {
        target: "队员乙".into(),
    })
    .await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    cb.send(C2sMsg::TeamAccept {
        leader: "队长甲".into(),
    })
    .await;
    tokio::time::sleep(Duration::from_millis(200)).await;

    drain(&mut ca, 500).await;
    drain(&mut cb, 500).await;

    // At least one must NOT have been kicked.
    let a_kicked = ca.received.iter().any(|m| matches!(m, S2cMsg::Kick { .. }));
    let b_kicked = cb.received.iter().any(|m| matches!(m, S2cMsg::Kick { .. }));
    assert!(
        !a_kicked && !b_kicked,
        "neither player should be kicked during party formation"
    );

    ca.quit().await;
    cb.quit().await;
    srv.shutdown().await;
}

/// 66 — TeamLeave removes player from party.
#[tokio::test]
async fn party_leave() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("pty2", "离队丙").await;
    c.send(C2sMsg::TeamLeave).await;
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

/// 67 — TeamKick removes member gracefully.
#[tokio::test]
async fn party_kick_no_crash() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("pty3", "踢人丁").await;
    c.send(C2sMsg::TeamKick {
        target: "nobody".into(),
    })
    .await;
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

/// 68 — Party combat: leader kills NPC, gets StateUpdate.
#[tokio::test]
async fn party_combat_leader_gets_state() {
    let srv = TestServer::spawn().await;
    let mut ca = TestClient::connect(srv.port).await;
    let mut cb = TestClient::connect(srv.port).await;

    ca.login("pty4a", "pty4a").await;
    cb.login("pty4b", "pty4b").await;
    ca.expect_login_ok().await;
    cb.expect_login_ok().await;
    ca.select_char("领队戊").await;
    cb.select_char("副将己").await;
    let (_, _, _, npcs) = ca.expect_enter_map_full().await;
    let _ = cb.expect_enter_map_full().await;

    let npc_id = npcs.into_iter().next().expect("need NPC").id;

    // Form party.
    ca.send(C2sMsg::TeamInvite {
        target: "副将己".into(),
    })
    .await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    cb.send(C2sMsg::TeamAccept {
        leader: "领队戊".into(),
    })
    .await;
    tokio::time::sleep(Duration::from_millis(100)).await;

    // Kill NPC.
    ca.kill_npc(&npc_id).await;
    drain(&mut ca, 400).await;

    let a_got_su = ca
        .received
        .iter()
        .any(|m| matches!(m, S2cMsg::StateUpdate { .. }));
    assert!(a_got_su, "leader (killer) should get StateUpdate");

    ca.quit().await;
    cb.quit().await;
    srv.shutdown().await;
}

/// 69 — Party invite to self is handled gracefully.
#[tokio::test]
async fn party_invite_self_no_crash() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("pty5", "自恋庚").await;
    c.send(C2sMsg::TeamInvite {
        target: "自恋庚".into(),
    })
    .await;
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
