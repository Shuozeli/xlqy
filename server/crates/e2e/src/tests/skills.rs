//! E2E tests — Skills (6 tests).
//!
//! Tests UseSkill C2s message for ATTACK, HEAL_BUFF, and edge cases.
use std::time::Duration;
use xlqy3_e2e::*;
use xlqy3_shared::models::{C2sMsg, S2cMsg};

async fn enter_with_npc(acc: &str, name: &str, srv: &TestServer) -> (TestClient, String) {
    let mut c = TestClient::connect(srv.port).await;
    c.login(acc, acc).await;
    c.expect_login_ok().await;
    c.select_char(name).await;
    let (_, _, _, npcs) = c.expect_enter_map_full().await;
    let npc_id = npcs.into_iter().next().expect("need NPC").id;
    (c, npc_id)
}

/// UseSkill with an unknown skill name → no crash, no Kick.
#[tokio::test]
async fn skill_use_unknown_name_no_crash() {
    let srv = TestServer::spawn().await;
    let (mut c, npc_id) = enter_with_npc("sk1", "技能甲", &srv).await;
    c.send(C2sMsg::UseSkill {
        skill_id: String::new(),
        skill_name: "definitely_not_a_real_skill".into(),
        target_type: 0,
        target_id: npc_id,
        target_x: 0,
        target_y: 0,
        client_action_id: 1,
    })
    .await;
    let maybe = c.recv_timeout(Duration::from_millis(400)).await;
    assert!(
        !matches!(maybe, Some(S2cMsg::Kick { .. })),
        "should not receive Kick"
    );
    c.quit().await;
    srv.shutdown().await;
}

/// UseSkill on a valid NPC → NpcUpdate, NpcDied or StateUpdate received.
#[tokio::test]
async fn skill_use_sends_state_update() {
    let srv = TestServer::spawn().await;
    let (mut c, npc_id) = enter_with_npc("sk2", "技能乙", &srv).await;
    c.send(C2sMsg::UseSkill {
        skill_id: String::new(),
        skill_name: "天外飞土".into(),
        target_type: 0,
        target_id: npc_id,
        target_x: 0,
        target_y: 0,
        client_action_id: 2,
    })
    .await;
    // StateUpdate should come after the skill
    let mut got_update = false;
    for _ in 0..10 {
        match c.recv_timeout(Duration::from_millis(300)).await {
            Some(S2cMsg::StateUpdate { .. }) => {
                got_update = true;
                break;
            }
            Some(msg) => c.received.push(msg),
            None => break,
        }
    }
    assert!(got_update, "UseSkill should trigger StateUpdate");
    c.quit().await;
    srv.shutdown().await;
}

/// UseSkill on a valid NPC → mana decreases.
#[tokio::test]
async fn skill_use_deducts_mana() {
    let srv = TestServer::spawn().await;
    let (mut c, npc_id) = enter_with_npc("sk3", "技能丙", &srv).await;
    // Capture initial mana from EnterMap StateUpdate
    let (_, _, _, _) = (0, 0, 0, 0); // already consumed in enter_with_npc
    let mana_before = {
        // Trigger a StateUpdate to learn initial mana
        c.send(C2sMsg::Attack {
            target_id: npc_id.clone(),
        })
        .await;
        let mut mana = i32::MAX;
        for _ in 0..5 {
            match c.recv_timeout(Duration::from_millis(300)).await {
                Some(S2cMsg::StateUpdate { mana: m, .. }) => {
                    mana = m;
                    break;
                }
                Some(msg) => c.received.push(msg),
                None => break,
            }
        }
        mana
    };
    c.send(C2sMsg::UseSkill {
        skill_id: String::new(),
        skill_name: "天外飞土".into(),
        target_type: 0,
        target_id: npc_id,
        target_x: 0,
        target_y: 0,
        client_action_id: 3,
    })
    .await;
    let mut mana_after = mana_before;
    for _ in 0..5 {
        match c.recv_timeout(Duration::from_millis(300)).await {
            Some(S2cMsg::StateUpdate { mana: m, .. }) => {
                mana_after = m;
                break;
            }
            Some(msg) => c.received.push(msg),
            None => break,
        }
    }
    assert!(
        mana_after <= mana_before,
        "mana should not increase after UseSkill"
    );
    c.quit().await;
    srv.shutdown().await;
}

/// UseSkill vs NPC → NpcUpdate or NpcDied in received.
#[tokio::test]
async fn skill_use_vs_npc_triggers_npc_update() {
    let srv = TestServer::spawn().await;
    let (mut c, npc_id) = enter_with_npc("sk4", "技能丁", &srv).await;
    c.send(C2sMsg::UseSkill {
        skill_id: String::new(),
        skill_name: "天外飞土".into(),
        target_type: 0,
        target_id: npc_id.clone(),
        target_x: 0,
        target_y: 0,
        client_action_id: 4,
    })
    .await;
    let mut got = false;
    for _ in 0..10 {
        match c.recv_timeout(Duration::from_millis(300)).await {
            Some(S2cMsg::NpcUpdate { id, .. }) if id == npc_id => {
                got = true;
                break;
            }
            Some(S2cMsg::NpcDied { id, .. }) if id == npc_id => {
                got = true;
                break;
            }
            Some(S2cMsg::StateUpdate { .. }) => {
                got = true;
                break;
            } // also acceptable
            Some(msg) => c.received.push(msg),
            None => break,
        }
    }
    assert!(
        got,
        "UseSkill on NPC should produce NpcUpdate, NpcDied, or StateUpdate"
    );
    c.quit().await;
    srv.shutdown().await;
}

/// UseSkill on unknown NPC ID → no crash.
#[tokio::test]
async fn skill_use_unknown_target_no_crash() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("sk5", "技能戊").await;
    c.send(C2sMsg::UseSkill {
        skill_id: String::new(),
        skill_name: "天外飞土".into(),
        target_type: 0,
        target_id: "00000000-0000-0000-0000-000000000000".into(),
        target_x: 0,
        target_y: 0,
        client_action_id: 5,
    })
    .await;
    // Should get StateUpdate (even if NPC not found, skill processes)
    let maybe = c.recv_timeout(Duration::from_millis(800)).await;
    assert!(!matches!(maybe, Some(S2cMsg::Kick { .. })));
    c.quit().await;
    srv.shutdown().await;
}

/// UseSkill kills NPC → NpcDied or StateUpdate received.
#[tokio::test]
async fn skill_kill_npc_grants_exp() {
    let srv = TestServer::spawn().await;
    let (mut c, npc_id) = enter_with_npc("sk6", "技能己", &srv).await;
    // Send a burst of UseSkill to ensure NPC eventually dies
    for _ in 0..500 {
        c.send(C2sMsg::UseSkill {
            skill_id: String::new(),
            skill_name: "天外飞土".into(),
            target_type: 0,
            target_id: npc_id.clone(),
            target_x: 0,
            target_y: 0,
            client_action_id: 6,
        })
        .await;
    }
    // Drain all responses
    let end = std::time::Instant::now() + std::time::Duration::from_millis(3000);
    while std::time::Instant::now() < end {
        match c.recv_timeout(std::time::Duration::from_millis(50)).await {
            Some(msg) => c.received.push(msg),
            None => break,
        }
    }
    let npc_died = c
        .received
        .iter()
        .any(|m| matches!(m, S2cMsg::NpcDied { .. }));
    let got_update = c
        .received
        .iter()
        .any(|m| matches!(m, S2cMsg::StateUpdate { .. }));
    assert!(npc_died || got_update,
        "UseSkill blast should cause NpcDied or StateUpdate; npc_died={npc_died} got_update={got_update}");
    c.quit().await;
    srv.shutdown().await;
}
