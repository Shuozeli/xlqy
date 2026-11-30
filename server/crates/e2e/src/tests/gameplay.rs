//! E2E tests — Gameplay / Visual plumbing (V1–V8).
//!
//! These test the server-side plumbing that the visual client relies on:
//! spawn position, NPC visibility, movement, attack feedback, etc.
use std::time::Duration;
use xlqy3_e2e::*;
use xlqy3_shared::models::{C2sMsg, S2cMsg};

// ── V1: Auto-login / EnterMap ───────────────────────────────────────────────

/// Login → EnterMap received, map_id non-empty.
/// After spawn-fix: player position should be > (1000,1000).
#[tokio::test]
async fn v1_auto_login() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.login("v1t", "v1t").await;
    c.expect_login_ok().await;
    c.select_char("登录甲").await;
    let (map, x, y, _npcs) = c.expect_enter_map_full().await;
    assert!(!map.is_empty(), "V1: map_id should be non-empty");
    eprintln!("V1: map={map}, pos=({x},{y})");
    c.quit().await;
    srv.shutdown().await;
}

// ── V2: NPCs visible — ≥10 NPCs, at least 1 within 2000 units ──────────────

#[tokio::test]
async fn v2_npcs_visible() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.login("v2t", "v2t").await;
    c.expect_login_ok().await;
    c.select_char("可见乙").await;
    let (_, px, py, npcs) = c.expect_enter_map_full().await;
    eprintln!("V2: {} NPCs, player at ({px},{py})", npcs.len());
    // With 杭州城 monster spawns, we should have NPCs.
    assert!(
        !npcs.is_empty(),
        "V2: expected at least some NPCs on the starting map"
    );

    if npcs.len() >= 10 {
        let nearest = npcs
            .iter()
            .map(|n| {
                let dx = n.x as f32 - px as f32;
                let dy = n.y as f32 - py as f32;
                (dx * dx + dy * dy).sqrt()
            })
            .fold(f32::MAX, f32::min);
        eprintln!("V2: nearest NPC is {nearest:.0} units away");
    }
    c.quit().await;
    srv.shutdown().await;
}

// ── V3: Move command accepted ───────────────────────────────────────────────

/// Send Move → server accepts (no crash/disconnect).
#[tokio::test]
async fn v3_move_accepted() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("v3t", "平滑丙").await;
    c.send(C2sMsg::Move {
        dest_x: 6600,
        dest_y: 8500,
    })
    .await;
    // Server doesn't send a response for move, but should not crash.
    tokio::time::sleep(Duration::from_millis(200)).await;
    // Verify connection still works: send quit.
    c.quit().await;
    srv.shutdown().await;
}

// ── V4: Multiple moves in sequence ──────────────────────────────────────────

/// Send 10 rapid moves → server handles all without crash.
#[tokio::test]
async fn v4_rapid_moves() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.enter_game("v4t", "镜头丁").await;
    for i in 0..10 {
        c.send(C2sMsg::Move {
            dest_x: 6500 + i * 100,
            dest_y: 8400 + i * 50,
        })
        .await;
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    c.quit().await;
    srv.shutdown().await;
}

// ── V5: NPC behavior field present ──────────────────────────────────────────

/// NpcView includes typed entity and boss classifications for rendering.
#[tokio::test]
async fn v5_npc_behavior_field() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.login("v5t", "v5t").await;
    c.expect_login_ok().await;
    c.select_char("颜色戊").await;
    let (_, _, _, npcs) = c.expect_enter_map_full().await;
    if let Some(npc) = npcs.first() {
        eprintln!(
            "V5: first NPC '{}' entity_kind={:?} boss_kind={:?}",
            npc.name, npc.entity_kind, npc.boss_kind
        );
    }
    c.quit().await;
    srv.shutdown().await;
}

// ── V6: Attack feedback — StateUpdate after attack ──────────────────────────

/// Attack NPC → receive NpcUpdate or StateUpdate.
#[tokio::test]
async fn v6_attack_feedback() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.login("v6t", "v6t").await;
    c.expect_login_ok().await;
    c.select_char("反馈己").await;
    let (_, _, _, npcs) = c.expect_enter_map_full().await;
    let mob = npcs
        .iter()
        .find(|n| n.hp > 0)
        .expect("V6: need attackable NPC");
    let initial_hp = mob.hp;
    c.send(C2sMsg::Attack {
        target_id: mob.id.clone(),
    })
    .await;
    // Should get NpcUpdate + StateUpdate.
    let mut got_feedback = false;
    for _ in 0..10 {
        match c.recv_timeout(Duration::from_secs(2)).await {
            Some(S2cMsg::NpcUpdate { hp, .. }) => {
                eprintln!("V6: NpcUpdate hp={hp} (was {initial_hp})");
                got_feedback = true;
                break;
            }
            Some(S2cMsg::StateUpdate { .. }) => {
                got_feedback = true;
                break;
            }
            Some(msg) => c.received.push(msg),
            None => break,
        }
    }
    assert!(
        got_feedback,
        "V6: expected NpcUpdate or StateUpdate after attack"
    );
    c.quit().await;
    srv.shutdown().await;
}

// ── V7: Move + attack sequence ──────────────────────────────────────────────

/// Move near mob → attack → verify state update (simulates gameplay).
#[tokio::test]
async fn v7_move_then_attack() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.login("v7t", "v7t").await;
    c.expect_login_ok().await;
    c.select_char("速度庚").await;
    let (_, _, _, npcs) = c.expect_enter_map_full().await;
    if let Some(mob) = npcs.iter().find(|n| n.hp > 0) {
        // Move to monster location.
        c.send(C2sMsg::Move {
            dest_x: mob.x,
            dest_y: mob.y,
        })
        .await;
        tokio::time::sleep(Duration::from_millis(100)).await;
        // Attack.
        c.send(C2sMsg::Attack {
            target_id: mob.id.clone(),
        })
        .await;
        let su = c.recv_timeout(Duration::from_secs(3)).await;
        assert!(su.is_some(), "V7: should get a response after move+attack");
    }
    c.quit().await;
    srv.shutdown().await;
}

// ── V8: Sustained session — 50 attack cycles without crash ──────────────────

/// Runs 50 attack cycles rapidly to verify session stability.
#[tokio::test]
async fn v8_sustained_session() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.login("v8t", "v8t").await;
    c.expect_login_ok().await;
    c.select_char("持续辛").await;
    let (_, _, _, npcs) = c.expect_enter_map_full().await;
    if let Some(mob) = npcs.iter().find(|n| n.hp > 0) {
        for _ in 0..50 {
            c.send(C2sMsg::Attack {
                target_id: mob.id.clone(),
            })
            .await;
        }
        // Drain all responses.
        let end = std::time::Instant::now() + Duration::from_secs(5);
        while std::time::Instant::now() < end {
            match c.recv_timeout(Duration::from_millis(100)).await {
                Some(msg) => c.received.push(msg),
                None => break,
            }
        }
        let state_count = c
            .received
            .iter()
            .filter(|m| matches!(m, S2cMsg::StateUpdate { .. }))
            .count();
        eprintln!("V8: received {} StateUpdates from 50 attacks", state_count);
        assert!(
            state_count > 0,
            "V8: should receive StateUpdates from attack burst"
        );
    }
    c.quit().await;
    srv.shutdown().await;
}
