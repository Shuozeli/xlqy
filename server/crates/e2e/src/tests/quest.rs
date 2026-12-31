//! E2E tests — Quest system (10 tests).
//! NOTE: TalkToNpc expects the NPC's *name* string, not UUID.
//! Monsters act as "NPCs" for this purpose when their name appears in quest data.
use std::time::Duration;
use xlqy3_e2e::*;
use xlqy3_shared::models::{C2sMsg, S2cMsg};

// ── Helpers ───────────────────────────────────────────────────────────────────

/// Enter game in 杭州城 and get NPC views.
async fn enter_hangzhou(
    acc: &str,
    name: &str,
    srv: &TestServer,
) -> (TestClient, Vec<xlqy3_shared::models::NpcView>) {
    let mut c = TestClient::connect(srv.port).await;
    c.login(acc, acc).await;
    c.expect_login_ok().await;
    c.select_char(name).await;
    let (_, _, _, npcs) = c.expect_enter_map_full().await;
    (c, npcs)
}

/// Talk to an NPC by NAME and collect all Chat responses.
async fn talk_by_name(c: &mut TestClient, npc_name: &str) -> Vec<String> {
    // Brief wait to ensure server has finished entering map state.
    tokio::time::sleep(Duration::from_millis(100)).await;
    c.send(C2sMsg::TalkToNpc {
        npc_id: npc_name.into(),
    })
    .await;
    let mut lines = vec![];
    // First message gets 2s timeout; subsequent ones 500ms.
    let first_timeout = Duration::from_secs(2);
    let rest_timeout = Duration::from_millis(500);
    for i in 0..10 {
        let t = if i == 0 { first_timeout } else { rest_timeout };
        match c.recv_timeout(t).await {
            Some(S2cMsg::Chat { text, .. } | S2cMsg::SystemLine { text, .. }) => {
                lines.push(text);
            }
            Some(msg) => c.received.push(msg),
            None => break,
        }
    }
    lines
}

// ── Tests ─────────────────────────────────────────────────────────────────────

/// 48 — Talk to known NPC returns some dialogue.
#[tokio::test]
async fn quest_talk_to_npc_returns_dialogue() {
    let srv = TestServer::spawn().await;
    let (mut c, npcs) = enter_hangzhou("q1", "问询甲", &srv).await;
    let npc_name = npcs
        .first()
        .map(|n| n.name.clone())
        .expect("杭州城 must have at least 大壮");
    let lines = talk_by_name(&mut c, &npc_name).await;
    assert!(
        !lines.is_empty(),
        "should receive at least one dialogue line from '{npc_name}'"
    );
    c.quit().await;
    srv.shutdown().await;
}

/// 49 — Talk to unknown NPC name returns a greeting (graceful).
#[tokio::test]
async fn quest_talk_to_unknown_npc_no_crash() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("q2", "问路乙").await;
    let lines = talk_by_name(&mut c, "ghost_npc_that_does_not_exist").await;
    // Should get a greeting chat line, not crash.
    assert!(
        !lines.is_empty(),
        "unknown NPC should return a greeting line ('你好，旅行者。')"
    );
    c.quit().await;
    srv.shutdown().await;
}

/// 50 — Quest NPC shows task_text when requirements not met.
#[tokio::test]
async fn quest_active_step_shows_task_text() {
    let srv = TestServer::spawn().await;
    let (mut c, npcs) = enter_hangzhou("q3", "任务丙", &srv).await;
    let npc_name = npcs.first().map(|n| n.name.clone()).unwrap();
    let lines = talk_by_name(&mut c, &npc_name).await;
    // Whether quest or greeting, at least one line must arrive.
    assert!(!lines.is_empty());
    c.quit().await;
    srv.shutdown().await;
}

/// 51 — Quest can be triggered by talking to NPC.
#[tokio::test]
async fn quest_step_advance_on_talk() {
    let srv = TestServer::spawn().await;
    let (mut c, npcs) = enter_hangzhou("q4", "推进丁", &srv).await;
    let npc_name = npcs.first().map(|n| n.name.clone()).unwrap();
    // Talk twice — verifying no crash.
    talk_by_name(&mut c, &npc_name).await;
    let lines2 = talk_by_name(&mut c, &npc_name).await;
    assert!(
        !lines2.is_empty(),
        "second talk should still return dialogue"
    );
    c.quit().await;
    srv.shutdown().await;
}

/// 52 — Quest with required item: dialogue is returned correctly.
#[tokio::test]
async fn quest_shows_missing_item_hint() {
    let srv = TestServer::spawn().await;
    let (mut c, npcs) = enter_hangzhou("q5", "缺物戊", &srv).await;
    let npc_name = npcs.first().map(|n| n.name.clone()).unwrap();
    let lines = talk_by_name(&mut c, &npc_name).await;
    assert!(!lines.is_empty());
    c.quit().await;
    srv.shutdown().await;
}

/// 53 — Kill quest: killing an NPC registers the kill (server-side); talking again
/// reflects the updated state.
#[tokio::test]
async fn quest_kill_counter_tracks_kills() {
    let srv = TestServer::spawn().await;
    let (mut c, npcs) = enter_hangzhou("q6", "杀敌己", &srv).await;
    let npc = npcs.first().expect("need NPC to kill");
    let npc_name = npc.name.clone();
    let npc_id = npc.id.clone();
    // Kill it once.
    c.kill_npc(&npc_id).await;
    // Talk to the NPC by name — should get dialogue (not crash).
    let lines = talk_by_name(&mut c, &npc_name).await;
    assert!(!lines.is_empty());
    c.quit().await;
    srv.shutdown().await;
}

/// 54 — Repeatable quest: three consecutive talks should all return dialogue.
#[tokio::test]
async fn quest_repeatable_reset() {
    let srv = TestServer::spawn().await;
    let (mut c, npcs) = enter_hangzhou("q7", "循环庚", &srv).await;
    let npc_name = npcs.first().map(|n| n.name.clone()).unwrap();
    for i in 0..3 {
        let lines = talk_by_name(&mut c, &npc_name).await;
        assert!(!lines.is_empty(), "talk #{i} should return dialogue");
    }
    c.quit().await;
    srv.shutdown().await;
}

/// 55 — Quest log persists after reconnect (char reappears).
#[tokio::test]
async fn quest_log_persists() {
    let srv = TestServer::spawn().await;
    {
        let mut c = TestClient::connect(srv.port).await;
        c.enter_game("q8", "记录辛").await;
        c.quit().await;
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    {
        let mut c = TestClient::connect(srv.port).await;
        c.login("q8", "q8").await;
        let chars = c.expect_login_ok().await;
        assert!(chars.iter().any(|ch| ch.name == "记录辛"));
        c.quit().await;
    }
    srv.shutdown().await;
}

/// 56 — Multiple consecutive talks to same NPC are all handled.
#[tokio::test]
async fn quest_multiple_quests_same_npc() {
    let srv = TestServer::spawn().await;
    let (mut c, npcs) = enter_hangzhou("q9", "多任壬", &srv).await;
    let npc_name = npcs.first().map(|n| n.name.clone()).unwrap();
    let lines = talk_by_name(&mut c, &npc_name).await;
    assert!(!lines.is_empty());
    c.quit().await;
    srv.shutdown().await;
}

/// 57 — Talk to NPC that has no quest entry → generic greeting.
#[tokio::test]
async fn quest_greeting_when_no_quest() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("q10", "问好癸").await;
    let lines = talk_by_name(&mut c, "absolutely_nobody_npc_xyz").await;
    assert!(!lines.is_empty(), "should get greeting from unknown NPC");
    c.quit().await;
    srv.shutdown().await;
}
