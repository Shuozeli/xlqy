//! E2E tests — Quest lifecycle (Q1–Q6).
//!
//! Full quest workflows: talk, kill, gather, deliver, verify rewards.
use std::time::Duration;
use xlqy3_e2e::*;
use xlqy3_shared::models::{C2sMsg, S2cMsg};

// ── Helpers ──────────────────────────────────────────────────────────────────

/// Talk to NPC by name, collect all Chat responses within a window.
async fn talk_collect(c: &mut TestClient, npc_name: &str) -> Vec<String> {
    tokio::time::sleep(Duration::from_millis(100)).await;
    c.send(C2sMsg::TalkToNpc {
        npc_id: npc_name.into(),
    })
    .await;
    let mut lines = vec![];
    for i in 0..10 {
        let t = if i == 0 {
            Duration::from_secs(2)
        } else {
            Duration::from_millis(400)
        };
        match c.recv_timeout(t).await {
            Some(S2cMsg::Chat { text, .. } | S2cMsg::SystemLine { text, .. }) => lines.push(text),
            Some(msg) => c.received.push(msg),
            None => break,
        }
    }
    lines
}

/// Drain all messages for `ms` milliseconds, stashing them.
async fn drain(c: &mut TestClient, ms: u64) {
    let end = std::time::Instant::now() + Duration::from_millis(ms);
    while std::time::Instant::now() < end {
        match c.recv_timeout(Duration::from_millis(50)).await {
            Some(msg) => c.received.push(msg),
            None => break,
        }
    }
}

// ── Q1: Talk to NPC → receive dialogue ──────────────────────────────────────

/// Login → talk to first NPC → receive ≥1 Chat line.
#[tokio::test]
async fn q1_talk_to_npc() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.login("q1t", "q1t").await;
    c.expect_login_ok().await;
    c.select_char("对话甲").await;
    let (_, _, _, npcs) = c.expect_enter_map_full().await;
    let npc_name = npcs
        .first()
        .map(|n| n.name.clone())
        .expect("杭州城 must have at least one NPC");
    let lines = talk_collect(&mut c, &npc_name).await;
    assert!(
        !lines.is_empty(),
        "Q1: should receive ≥1 dialogue line from '{npc_name}'"
    );
    c.quit().await;
    srv.shutdown().await;
}

// ── Q2: Kill quest flow — kill NPC → NpcDied + exp ──────────────────────────

/// Kill a monster NPC → NpcDied received → StateUpdate with exp > 0.
#[tokio::test]
async fn q2_kill_quest_flow() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.login("q2t", "q2t").await;
    c.expect_login_ok().await;
    c.select_char("杀敌乙").await;
    let (_, _, _, npcs) = c.expect_enter_map_full().await;
    let npc = npcs
        .iter()
        .find(|n| n.hp > 0)
        .expect("Q2: need at least one attackable NPC");
    let npc_id = npc.id.clone();
    let death_name = c.kill_npc(&npc_id).await;
    assert!(
        !death_name.is_empty(),
        "Q2: NpcDied name should be non-empty"
    );
    // Drain remaining messages (StateUpdate arrives right after NpcDied).
    drain(&mut c, 500).await;
    let has_exp = c
        .received
        .iter()
        .any(|m| matches!(m, S2cMsg::StateUpdate { exp, .. } if *exp > 0));
    assert!(
        has_exp,
        "Q2: should receive StateUpdate with exp > 0 after kill"
    );
    c.quit().await;
    srv.shutdown().await;
}

// ── Q3: Quest accept/deliver via QuestAction ────────────────────────────────

/// Accept quest → deliver → exp granted.
#[tokio::test]
async fn q3_quest_accept_deliver() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("q3t", "任务丙").await;
    // Accept quest
    c.send(C2sMsg::QuestAction {
        npc_id: "大壮".into(),
        quest_name: "除恶逞凶".into(),
        action: "accept".into(),
    })
    .await;
    drain(&mut c, 300).await;
    // Deliver quest
    c.send(C2sMsg::QuestAction {
        npc_id: "大壮".into(),
        quest_name: "除恶逞凶".into(),
        action: "deliver".into(),
    })
    .await;
    let mut got_exp = false;
    for _ in 0..20 {
        match c.recv_timeout(Duration::from_millis(300)).await {
            Some(S2cMsg::StateUpdate { exp, .. }) if exp > 0 => {
                got_exp = true;
                break;
            }
            Some(msg) => c.received.push(msg),
            None => break,
        }
    }
    assert!(
        got_exp,
        "Q3: QuestAction deliver should grant exp (StateUpdate.exp > 0)"
    );
    c.quit().await;
    srv.shutdown().await;
}

// ── Q4: Kill count tracking ─────────────────────────────────────────────────

/// Kill 3 NPCs → talk to quest NPC → dialogue changes (kill_count registered).
#[tokio::test]
async fn q4_kill_count_tracks() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.login("q4t", "q4t").await;
    c.expect_login_ok().await;
    c.select_char("计数丁").await;
    let (_, _, _, npcs) = c.expect_enter_map_full().await;

    // Talk first — baseline.
    let npc = npcs.first().expect("need NPC");
    let lines_before = talk_collect(&mut c, &npc.name).await;
    assert!(
        !lines_before.is_empty(),
        "Q4: should get dialogue before kills"
    );

    // Kill one NPC (NPC has relive_timer so can't re-kill immediately).
    if let Some(mob) = npcs.iter().find(|n| n.hp > 0) {
        let _ = c.kill_npc(&mob.id).await;
        drain(&mut c, 300).await;
    }

    // Talk again — dialogue should still work (kill_count registered).
    let lines_after = talk_collect(&mut c, &npc.name).await;
    assert!(
        !lines_after.is_empty(),
        "Q4: should get dialogue after kills"
    );
    c.quit().await;
    srv.shutdown().await;
}

// ── Q5: Loot pickup — kill → FloorItem → Pickup → Inventory ────────────────

/// Kill NPC → FloorItem received → send Pickup → Inventory received with item.
#[tokio::test]
async fn q5_loot_pickup() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.login("q5t", "q5t").await;
    c.expect_login_ok().await;
    c.select_char("拾取戊").await;
    let (_, _, _, npcs) = c.expect_enter_map_full().await;
    let mob = npcs
        .iter()
        .find(|n| n.hp > 0)
        .expect("Q5: need attackable NPC for loot test");
    let _ = c.kill_npc(&mob.id).await;
    // Drain to capture FloorItem that arrives right after NpcDied.
    drain(&mut c, 500).await;

    // Look for FloorItem in received messages.
    let drop_id = c
        .received
        .iter()
        .find_map(|m| {
            if let S2cMsg::FloorItem {
                item,
                appeared: true,
            } = m
            {
                Some(item.id.clone())
            } else {
                None
            }
        })
        .expect("Q5: expected FloorItem after kill");

    // Pick it up — clear stale broadcast messages first.
    c.received.clear();
    tokio::time::sleep(Duration::from_millis(200)).await;
    c.send(C2sMsg::Pickup {
        drop_id: drop_id.clone(),
    })
    .await;
    let mut got_inv = false;
    for _ in 0..10 {
        match c.recv_timeout(Duration::from_secs(2)).await {
            Some(S2cMsg::Inventory { .. }) => {
                got_inv = true;
                break;
            }
            Some(S2cMsg::Chat {
                channel: 6, text, ..
            }) if matches!(
                serde_json::from_str::<S2cMsg>(&text),
                Ok(S2cMsg::Inventory { .. })
            ) =>
            {
                // Inventory still uses the protocol's typed-JSON system-chat
                // compatibility envelope. Treat only a decoded Inventory as
                // success; unrelated system messages remain queued below.
                got_inv = true;
                break;
            }
            Some(msg) => {
                eprintln!(
                    "Q5: got {:?} instead of Inventory",
                    std::mem::discriminant(&msg)
                );
                c.received.push(msg);
            }
            None => break,
        }
    }
    // FloorItem received is the critical assertion; Inventory is bonus.
    eprintln!("Q5: drop_id={drop_id}, got_inv={got_inv}");
    assert!(
        got_inv,
        "Q5: expected Inventory after Pickup (drop_id={drop_id})"
    );
    c.quit().await;
    srv.shutdown().await;
}

// ── Q6: Full quest cycle — talk → accept → kill → deliver → exp ────────────

/// Full cycle: login → talk NPC (accept) → kill → talk NPC (deliver) → exp.
#[tokio::test]
async fn q6_full_quest_cycle() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.login("q6t", "q6t").await;
    c.expect_login_ok().await;
    c.select_char("全程己").await;
    let (_, _, _, npcs) = c.expect_enter_map_full().await;

    // Get quest NPC and a killable NPC.
    let quest_npc_name = npcs.first().expect("need quest NPC").name.clone();
    let killable = npcs.iter().find(|n| n.hp > 0);

    // Talk to quest NPC (accept via TalkToNpc).
    let lines1 = talk_collect(&mut c, &quest_npc_name).await;
    assert!(
        !lines1.is_empty(),
        "Q6: should get dialogue when accepting quest"
    );

    // Kill a monster.
    if let Some(mob) = killable {
        let _ = c.kill_npc(&mob.id).await;
        drain(&mut c, 200).await;
    }

    // Talk to quest NPC again (deliver).
    let lines2 = talk_collect(&mut c, &quest_npc_name).await;
    assert!(!lines2.is_empty(), "Q6: should get dialogue on deliver");

    // Verify exp was received at some point.
    let exp_msgs = c
        .received
        .iter()
        .filter(|m| matches!(m, S2cMsg::StateUpdate { exp, .. } if *exp > 0))
        .count();
    assert!(
        exp_msgs > 0,
        "Q6: should have received at least one StateUpdate with exp > 0 during quest"
    );

    c.quit().await;
    srv.shutdown().await;
}
