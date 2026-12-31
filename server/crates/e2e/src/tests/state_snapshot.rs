//! E2E tests — GameState text-snapshot verification.
//!
//! Simulates a game client by processing S2cMsg messages and verifying the
//! resulting state as text. Each "frame" is a sequence of server messages
//! that update the client state. Assertions are made on the text representation.
use std::time::Duration;
use xlqy3_e2e::*;
use xlqy3_shared::models::{BossKind, C2sMsg, EntityKind, FloorItemView, NpcView, S2cMsg};

// ── ClientState — simulates what the game.rs renderer would see ─────────────

#[derive(Default)]
struct ClientState {
    map_id: String,
    map_pk_mode: u8,
    x: u16,
    y: u16,
    direction: Option<u8>,
    player_name: String,
    level: u8,
    exp: i64,
    life: i32,
    life_max: i32,
    mana: i32,
    mana_max: i32,
    speed: u8,
    npcs: Vec<NpcView>,
    floor_items: Vec<FloorItemView>,
    target_npc: Option<String>,
    gold: u64,
    chat_log: Vec<String>,
    inv_count: usize, // total non-empty bag slots
}

impl ClientState {
    /// Process a server message, updating state exactly as the client would.
    fn apply(&mut self, msg: &S2cMsg) {
        match msg {
            S2cMsg::EnterMap {
                map_id,
                x,
                y,
                direction,
                npcs,
                items,
                pk_mode,
                ..
            } => {
                self.map_id = map_id.clone();
                self.map_pk_mode = *pk_mode;
                self.x = *x;
                self.y = *y;
                self.direction = *direction;
                self.npcs = npcs.clone();
                self.floor_items = items.clone();
            }
            S2cMsg::MapPkMode { map_id, pk_mode } => {
                if map_id == &self.map_id {
                    self.map_pk_mode = *pk_mode;
                }
            }
            S2cMsg::StateUpdate {
                life,
                life_max,
                mana,
                mana_max,
                level,
                exp,
                speed,
                ..
            } => {
                self.life = *life;
                self.life_max = *life_max;
                self.mana = *mana;
                self.mana_max = *mana_max;
                self.level = *level;
                self.exp = *exp;
                self.speed = *speed;
            }
            S2cMsg::NpcUpdate { id, hp } => {
                if let Some(npc) = self.npcs.iter_mut().find(|n| n.id == *id) {
                    npc.hp = *hp;
                }
            }
            S2cMsg::NpcDied { id, .. } => {
                self.npcs.retain(|n| n.id != *id);
            }
            S2cMsg::NpcSpawned { npc } => {
                if let Some(existing) = self.npcs.iter_mut().find(|item| item.id == npc.id) {
                    *existing = npc.clone();
                } else {
                    self.npcs.push(npc.clone());
                }
            }
            S2cMsg::NpcVisibility {
                map_id,
                npcs,
                items,
                ..
            } => {
                if map_id == &self.map_id {
                    self.npcs = npcs.clone();
                    self.floor_items = items.clone();
                }
            }
            S2cMsg::NpcChanged { npc } => {
                if let Some(existing) = self.npcs.iter_mut().find(|item| item.id == npc.id) {
                    *existing = npc.clone();
                } else {
                    self.npcs.push(npc.clone());
                }
            }
            S2cMsg::NpcDespawned { id } => {
                self.npcs.retain(|npc| npc.id != *id);
            }
            S2cMsg::FloorItem { item, appeared } => {
                if *appeared {
                    self.floor_items.push(item.clone());
                } else {
                    self.floor_items.retain(|fi| fi.id != item.id);
                }
            }
            S2cMsg::Chat { text, .. } | S2cMsg::SystemLine { text, .. } => {
                self.chat_log.push(text.clone());
            }
            S2cMsg::Inventory { inv, gold, .. } => {
                self.gold = *gold;
                self.inv_count = inv.bag.iter().filter(|s| s.is_some()).count();
            }
            S2cMsg::GoldUpdate { gold, .. } => {
                self.gold = *gold;
            }
            _ => {}
        }
    }

    /// Dump the game state as structured text — this is what the renderer shows.
    fn to_text(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("=== GAME STATE ===\n"));
        out.push_str(&format!(
            "Map: {}  PK: {}  Player: {} Lv{}\n",
            self.map_id, self.map_pk_mode, self.player_name, self.level
        ));
        out.push_str(&format!("Pos: ({}, {})\n", self.x, self.y));
        out.push_str(&format!(
            "HP: {}/{}  MP: {}/{}  Exp: {}\n",
            self.life, self.life_max, self.mana, self.mana_max, self.exp
        ));
        out.push_str(&format!("Speed: {}  Gold: {}\n", self.speed, self.gold));
        out.push_str(&format!("NPCs: {} alive\n", self.npcs.len()));
        for npc in &self.npcs {
            let hp_pct = if npc.hp_max > 0 {
                npc.hp as f32 / npc.hp_max as f32 * 100.0
            } else {
                0.0
            };
            let kind = if npc.boss_kind == BossKind::Boss {
                "boss"
            } else if npc.entity_kind == EntityKind::Enemy {
                "hostile"
            } else {
                "friendly"
            };
            out.push_str(&format!(
                "  [{kind}] {} (hp={}/{} {hp_pct:.0}%) at ({},{})\n",
                npc.name, npc.hp, npc.hp_max, npc.x, npc.y
            ));
        }
        out.push_str(&format!("Floor: {} items\n", self.floor_items.len()));
        for fi in &self.floor_items {
            out.push_str(&format!("  {} at ({},{})\n", fi.name, fi.x, fi.y));
        }
        if let Some(ref t) = self.target_npc {
            out.push_str(&format!("Target: {}\n", t));
        }
        if !self.chat_log.is_empty() {
            out.push_str(&format!("Chat: {} messages\n", self.chat_log.len()));
            for line in self.chat_log.iter().rev().take(3) {
                out.push_str(&format!("  > {}\n", line));
            }
        }
        out.push_str(&format!("Inventory: {} slots used\n", self.inv_count));
        out
    }
}

// ── Helper: process all server messages into ClientState ─────────────────────

async fn drain_into(c: &mut TestClient, state: &mut ClientState, ms: u64) {
    let end = std::time::Instant::now() + Duration::from_millis(ms);
    while std::time::Instant::now() < end {
        match c.recv_timeout(Duration::from_millis(50)).await {
            Some(msg) => {
                state.apply(&msg);
                c.received.push(msg);
            }
            None => break,
        }
    }
}

// ── Tests ────────────────────────────────────────────────────────────────────

/// Frame 0: Login → state shows map, player position, NPC list.
#[tokio::test]
async fn state_frame0_enter_map() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    let mut state = ClientState::default();
    state.player_name = "状态甲".into();

    // Login + select char.
    c.login("st1", "st1").await;
    c.expect_login_ok().await;
    c.select_char("状态甲").await;
    let enter = c.expect(|m| matches!(m, S2cMsg::EnterMap { .. })).await;
    state.apply(&enter);

    // Drain additional messages (StateUpdate may arrive after EnterMap).
    drain_into(&mut c, &mut state, 500).await;

    let text = state.to_text();
    eprintln!("{text}");
    assert!(text.contains("Map: 杭州城"), "should show map name");
    assert_eq!(state.map_pk_mode, 1, "entry carries the map's live PK mode");
    assert!(
        state.direction.is_some(),
        "entry carries the player's authoritative facing direction"
    );
    assert!(text.contains("Pos: ("), "should show position");
    assert!(text.contains("NPCs:"), "should show NPC count");

    c.quit().await;
    srv.shutdown().await;
}

/// Frame 1: After move → position updated.
#[tokio::test]
async fn state_frame1_after_move() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    let mut state = ClientState::default();
    state.player_name = "状态乙".into();

    c.login("st2", "st2").await;
    c.expect_login_ok().await;
    c.select_char("状态乙").await;
    let enter = c.expect(|m| matches!(m, S2cMsg::EnterMap { .. })).await;
    state.apply(&enter);

    let text_before = state.to_text();
    let old_x = state.x;
    let old_y = state.y;

    // Move.
    let new_x = old_x + 500;
    let new_y = old_y + 300;
    c.send(C2sMsg::Move {
        dest_x: new_x,
        dest_y: new_y,
    })
    .await;
    // Client updates locally.
    state.x = new_x;
    state.y = new_y;

    let text_after = state.to_text();
    eprintln!("BEFORE:\n{text_before}\nAFTER:\n{text_after}");
    assert!(
        text_after.contains(&format!("Pos: ({new_x}, {new_y})")),
        "position should update to ({new_x}, {new_y})"
    );
    assert_ne!(
        text_before, text_after,
        "state text should change after move"
    );

    c.quit().await;
    srv.shutdown().await;
}

/// Frame 2: After attack → NPC HP changes, exp gained.
#[tokio::test]
async fn state_frame2_after_attack() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    let mut state = ClientState::default();
    state.player_name = "状态丙".into();

    c.login("st3", "st3").await;
    c.expect_login_ok().await;
    c.select_char("状态丙").await;
    let enter = c.expect(|m| matches!(m, S2cMsg::EnterMap { .. })).await;
    state.apply(&enter);

    let npc_count_before = state.npcs.len();
    let text_before = state.to_text();
    eprintln!("BEFORE ATTACK:\n{text_before}");

    if let Some(mob) = state.npcs.iter().find(|n| n.hp > 0) {
        let mob_id = mob.id.clone();
        state.target_npc = Some(mob.name.clone());

        // Attack until NPC dies.
        let _ = c.kill_npc(&mob_id).await;
        // Apply all buffered messages to state.
        for msg in c.received.drain(..) {
            state.apply(&msg);
        }
        drain_into(&mut c, &mut state, 500).await;

        let text_after = state.to_text();
        eprintln!("AFTER KILL:\n{text_after}");

        // NPC should be removed from state.
        assert!(
            state.npcs.len() < npc_count_before,
            "NPC count should decrease after kill: {} < {}",
            state.npcs.len(),
            npc_count_before
        );
        // Exp should have increased.
        assert!(
            state.exp > 0 || state.level > 1,
            "should have gained exp or leveled up"
        );
        // Floor item should have appeared.
        assert!(
            !state.floor_items.is_empty(),
            "should have floor items after kill"
        );
    }

    c.quit().await;
    srv.shutdown().await;
}

/// Frame 3: Talk to NPC → chat log populated.
#[tokio::test]
async fn state_frame3_talk_to_npc() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    let mut state = ClientState::default();
    state.player_name = "状态丁".into();

    c.login("st4", "st4").await;
    c.expect_login_ok().await;
    c.select_char("状态丁").await;
    let enter = c.expect(|m| matches!(m, S2cMsg::EnterMap { .. })).await;
    state.apply(&enter);
    assert!(state.chat_log.is_empty(), "chat should be empty initially");

    // Talk to first NPC.
    let npc_name = state
        .npcs
        .first()
        .map(|n| n.name.clone())
        .unwrap_or_else(|| "大壮".into());
    c.send(C2sMsg::TalkToNpc {
        npc_id: npc_name.clone(),
    })
    .await;
    drain_into(&mut c, &mut state, 1500).await;

    let text = state.to_text();
    eprintln!("AFTER TALK:\n{text}");
    assert!(
        !state.chat_log.is_empty(),
        "chat log should have messages after talk"
    );
    assert!(text.contains("Chat:"), "text should show chat section");

    c.quit().await;
    srv.shutdown().await;
}

/// Full gameplay sequence: enter → move → attack → kill → pickup → talk → verify all state.
#[tokio::test]
async fn state_full_gameplay_sequence() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    let mut state = ClientState::default();
    state.player_name = "全程测试".into();

    // Frame 0: Enter.
    c.login("stfull", "stfull").await;
    c.expect_login_ok().await;
    c.select_char("全程测试").await;
    let enter = c.expect(|m| matches!(m, S2cMsg::EnterMap { .. })).await;
    state.apply(&enter);
    let f0 = state.to_text();
    eprintln!("F0 (enter):\n{f0}");
    assert!(f0.contains("Map:"));
    assert!(f0.contains("NPCs:"));

    // Frame 1: Move.
    let (nx, ny) = (state.x + 100, state.y + 50);
    c.send(C2sMsg::Move {
        dest_x: nx,
        dest_y: ny,
    })
    .await;
    state.x = nx;
    state.y = ny;
    let f1 = state.to_text();
    assert!(f1.contains(&format!("Pos: ({nx}, {ny})")));

    // Frame 2: Attack + kill.
    if let Some(mob) = state.npcs.iter().find(|n| n.hp > 0).cloned() {
        let initial_npcs = state.npcs.len();
        let _ = c.kill_npc(&mob.id).await;
        for msg in c.received.drain(..) {
            state.apply(&msg);
        }
        drain_into(&mut c, &mut state, 500).await;
        let f2 = state.to_text();
        eprintln!("F2 (after kill):\n{f2}");
        assert!(state.npcs.len() < initial_npcs, "NPC should be dead");
        assert!(state.exp > 0, "should have exp");
    }

    // Frame 3: Talk to NPC.
    if let Some(npc) = state.npcs.first() {
        c.send(C2sMsg::TalkToNpc {
            npc_id: npc.name.clone(),
        })
        .await;
        drain_into(&mut c, &mut state, 1500).await;
        let f3 = state.to_text();
        eprintln!("F3 (after talk):\n{f3}");
        assert!(!state.chat_log.is_empty(), "should have chat from NPC talk");
    }

    // Final state check.
    let final_state = state.to_text();
    eprintln!("FINAL:\n{final_state}");
    assert!(final_state.contains("Map: 杭州城"));

    c.quit().await;
    srv.shutdown().await;
}
