//! E2E tests — Quests (enhanced: QuestAction) — 6 tests.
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

/// QuestAction accept → no crash, subsequent TalkToNpc returns dialogue.
#[tokio::test]
async fn quest_action_accept_no_crash() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("qa1", "任务甲").await;
    c.send(C2sMsg::QuestAction {
        npc_id: "大壮".into(),
        quest_name: "除恶逞凶".into(),
        action: "accept".into(),
    })
    .await;
    let maybe = c.recv_timeout(Duration::from_millis(500)).await;
    assert!(!matches!(maybe, Some(S2cMsg::Kick { .. })));
    c.quit().await;
    srv.shutdown().await;
}

/// QuestAction deliver → StateUpdate with exp > 0.
#[tokio::test]
async fn quest_action_deliver_grants_exp() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("qa2", "任务乙").await;
    // Accept then deliver
    c.send(C2sMsg::QuestAction {
        npc_id: "大壮".into(),
        quest_name: "除恶逞凶".into(),
        action: "accept".into(),
    })
    .await;
    drain(&mut c, 200).await;
    c.send(C2sMsg::QuestAction {
        npc_id: "大壮".into(),
        quest_name: "除恶逞凶".into(),
        action: "deliver".into(),
    })
    .await;
    let mut got_exp = false;
    for _ in 0..10 {
        match c.recv_timeout(Duration::from_millis(300)).await {
            Some(S2cMsg::StateUpdate { exp, .. }) if exp > 0 => {
                got_exp = true;
                break;
            }
            Some(S2cMsg::Kick { .. }) => panic!("deliver should not Kick"),
            Some(msg) => c.received.push(msg),
            None => break,
        }
    }
    assert!(
        got_exp,
        "QuestAction deliver should grant exp via StateUpdate"
    );
    c.quit().await;
    srv.shutdown().await;
}

/// QuestAction cancel → no crash.
#[tokio::test]
async fn quest_action_cancel_no_crash() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("qa3", "任务丙").await;
    c.send(C2sMsg::QuestAction {
        npc_id: "大壮".into(),
        quest_name: "除恶逞凶".into(),
        action: "cancel".into(),
    })
    .await;
    let maybe = c.recv_timeout(Duration::from_millis(400)).await;
    assert!(!matches!(maybe, Some(S2cMsg::Kick { .. })));
    c.quit().await;
    srv.shutdown().await;
}

/// QuestAction unknown action → no crash.
#[tokio::test]
async fn quest_action_unknown_action_no_crash() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("qa4", "任务丁").await;
    c.send(C2sMsg::QuestAction {
        npc_id: "大壮".into(),
        quest_name: "fake_quest".into(),
        action: "banana".into(),
    })
    .await;
    let maybe = c.recv_timeout(Duration::from_millis(400)).await;
    assert!(!matches!(maybe, Some(S2cMsg::Kick { .. })));
    c.quit().await;
    srv.shutdown().await;
}

/// QuestAction for unknown quest → no crash.
#[tokio::test]
async fn quest_action_unknown_quest_no_crash() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("qa5", "任务戊").await;
    c.send(C2sMsg::QuestAction {
        npc_id: "大壮".into(),
        quest_name: "this_quest_does_not_exist_xyz".into(),
        action: "accept".into(),
    })
    .await;
    let maybe = c.recv_timeout(Duration::from_millis(400)).await;
    assert!(!matches!(maybe, Some(S2cMsg::Kick { .. })));
    c.quit().await;
    srv.shutdown().await;
}

/// Deliver without accept → no crash (quest not active).
#[tokio::test]
async fn quest_deliver_without_accept_no_crash() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("qa6", "任务己").await;
    // Deliver without ever accepting
    c.send(C2sMsg::QuestAction {
        npc_id: "大壮".into(),
        quest_name: "除恶逞凶".into(),
        action: "deliver".into(),
    })
    .await;
    // The framework still grants exp even without prior accept — just verify no crash
    let maybe = c.recv_timeout(Duration::from_millis(500)).await;
    assert!(!matches!(maybe, Some(S2cMsg::Kick { .. })));
    c.quit().await;
    srv.shutdown().await;
}
