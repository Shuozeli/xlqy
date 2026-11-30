//! framework.rs — reusable e2e test helpers for xlqy3.
//!
//! # Usage
//!
//! ```rust,no_run
//! #[tokio::test]
//! async fn my_test() {
//!     let srv = TestServer::spawn().await;
//!     let mut c = TestClient::connect(srv.port).await;
//!     c.login("alice", "pw").await;
//!     c.select_char("Hero").await;
//!     let map = c.expect_enter_map().await;
//!     assert_eq!(map, "杭州城");
//!     srv.shutdown().await;
//! }
//! ```

use anyhow::Result;
use rand::SeedableRng;
use std::path::PathBuf;
use std::time::Duration;
use tokio::io::{BufReader, BufWriter};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use xlqy3_shared::{
    codec::{read_frame, write_frame},
    encode::{decode_c2s, decode_s2c, encode_c2s, encode_s2c},
    models::{
        C2sMsg, CharBrief, CraftOperation, CraftPhase, EntityInteraction, EntityKind, EntityState,
        FloorItemView, ItemSlot, NpcView, PlayerState, S2cMsg,
    },
};

fn enc(msg: &S2cMsg) -> Vec<u8> {
    encode_s2c(msg)
}

// ── Data directory ────────────────────────────────────────────────────────────

/// Path to the real game data/ directory used by all test servers.
pub fn data_dir() -> PathBuf {
    // Cargo's CARGO_MANIFEST_DIR points to crates/e2e; navigate up 4 levels.
    let manifest_dir = env!("CARGO_MANIFEST_DIR");
    PathBuf::from(manifest_dir)
        .join("../../../data")
        .canonicalize()
        .expect("data/ directory not found — run tests from engine/")
}

// ── TestServer ────────────────────────────────────────────────────────────────

/// An in-process server spawned on a random port for a single test.
pub struct TestServer {
    pub port: u16,
    pub storage_url: String,
    _handle: JoinHandle<()>,
    // Channel to signal shutdown
    shutdown_tx: tokio::sync::oneshot::Sender<()>,
}

impl TestServer {
    /// Spawn a server on an OS-assigned port with an isolated Redis key prefix.
    pub async fn spawn() -> Self {
        Self::spawn_with_data(data_dir()).await
    }

    pub async fn spawn_with_data(data: PathBuf) -> Self {
        // Bind to port 0 → OS picks a free port.
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let port = listener.local_addr().unwrap().port();

        let redis_base =
            std::env::var("XLQY_REDIS_URL").unwrap_or_else(|_| "redis://127.0.0.1:6379/0".into());
        let storage_url = format!(
            "{}#xlqy3_e2e_{}",
            redis_base.split('#').next().unwrap(),
            port
        );
        clear_storage(&storage_url).expect("clear e2e Redis storage");

        // Load world state.
        let npc_templates = Self::load_npc_templates(&data).unwrap_or_default();
        let quests = Self::load_quests(&data);

        let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();

        let storage_url_for_loop = storage_url.clone();
        let data2 = data.clone();

        let handle = tokio::spawn(async move {
            tokio::select! {
                _ = Self::run_accept_loop(listener, storage_url_for_loop, npc_templates, quests, data2) => {}
                _ = shutdown_rx => {}
            }
        });

        TestServer {
            port,
            storage_url,
            _handle: handle,
            shutdown_tx,
        }
    }

    async fn run_accept_loop(
        listener: TcpListener,
        storage_url: String,
        npc_templates: std::collections::HashMap<String, xlqy3_shared::models::NpcTemplate>,
        quests: std::sync::Arc<QuestCat>,
        data: PathBuf,
    ) {
        use std::sync::Arc;
        use tokio::sync::Mutex;

        let world = {
            let mut w = crate::framework::mk_world(npc_templates);
            Self::spawn_maps(&mut w, &data);
            Arc::new(Mutex::new(w))
        };

        loop {
            let Ok((stream, peer)) = listener.accept().await else {
                break;
            };
            let db = storage_url.clone();
            let w = Arc::clone(&world);
            let q = Arc::clone(&quests);
            tokio::spawn(async move {
                if let Err(e) =
                    crate::framework::run_session(stream, peer.to_string(), w, db, q).await
                {
                    tracing::debug!("[{peer}] session: {e}");
                }
            });
        }
    }

    pub async fn shutdown(self) {
        let _ = self.shutdown_tx.send(());
        // Give server tasks a moment to finish.
        tokio::time::sleep(Duration::from_millis(50)).await;
        let _ = clear_storage(&self.storage_url);
    }

    fn load_npc_templates(
        data: &PathBuf,
    ) -> Result<std::collections::HashMap<String, xlqy3_shared::models::NpcTemplate>> {
        let dir = data.join("monsters");
        let mut map = std::collections::HashMap::new();
        if !dir.exists() {
            return Ok(map);
        }
        for entry in std::fs::read_dir(&dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let fname = path.file_name().and_then(|f| f.to_str()).unwrap_or("");
            if matches!(
                fname,
                "catalogue.json" | "by_map.json" | "friendly_npcs.json" | "monsters.json"
            ) {
                continue;
            }
            let raw = std::fs::read_to_string(&path)?;
            let ts: Vec<xlqy3_shared::models::NpcTemplate> =
                serde_json::from_str(&raw).unwrap_or_default();
            for mut t in ts {
                if t.template_id.is_empty() {
                    t.template_id = format!("npc-template/npc-list/{}", t.name);
                }
                map.insert(t.template_id.clone(), t);
            }
        }
        Ok(map)
    }

    fn load_quests(data: &PathBuf) -> std::sync::Arc<QuestCat> {
        // Load quest catalogue from data/quests/
        let dir = data.join("quests");
        let mut cat = QuestCat::default();
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                let fname = path.file_name().and_then(|f| f.to_str()).unwrap_or("");
                if fname == "catalogue.json"
                    || path.extension().and_then(|e| e.to_str()) != Some("json")
                {
                    continue;
                }
                if let Ok(raw) = std::fs::read_to_string(&path) {
                    if let Ok(q) = serde_json::from_str::<QuestDef>(&raw) {
                        for step in &q.steps {
                            for npc in &step.npc_names {
                                cat.by_npc
                                    .entry(npc.clone())
                                    .or_default()
                                    .push(q.id.clone());
                            }
                        }
                        cat.defs.insert(q.id.clone(), q);
                    }
                }
            }
        }
        std::sync::Arc::new(cat)
    }

    fn spawn_maps(world: &mut ServerWorld, data: &PathBuf) {
        let by_map_path = data.join("monsters").join("by_map.json");
        if !by_map_path.exists() {
            return;
        }
        let Ok(raw) = std::fs::read_to_string(&by_map_path) else {
            return;
        };
        let Ok(by_map): Result<std::collections::HashMap<String, Vec<SpawnEntry>>, _> =
            serde_json::from_str(&raw)
        else {
            return;
        };

        use xlqy3_shared::models::NpcInstance;

        for (map_name, entries) in &by_map {
            let map = world
                .maps
                .entry(map_name.clone())
                .or_insert_with(|| MapInstance::new(map_name.clone()));

            for e in entries {
                if e.npc_type != "monster" {
                    continue;
                }
                let Some(source_template) = world.npc_templates.get(&e.template_id) else {
                    continue;
                };
                let mut tmpl = source_template.clone();
                if tmpl.life_max <= 0 {
                    // Several fixed quest actors (notably Hangzhou's 大壮)
                    // intentionally have no NpcList row and therefore retain
                    // zero source combat stats. The historical E2E slice uses
                    // its explicit per-map combat fixture for those actors;
                    // keep that test-only override without changing the
                    // production source template or placement identity.
                    if let Some(fixture) = world
                        .npc_templates
                        .values()
                        .find(|candidate| candidate.name == e.name && candidate.life_max > 0)
                    {
                        let source_id = tmpl.template_id.clone();
                        tmpl = fixture.clone();
                        tmpl.template_id = source_id;
                        tmpl.entity_kind = e.entity_kind;
                        tmpl.chr_file = e.chr_file.clone();
                        tmpl.interaction = e.interaction;
                        tmpl.source_action = e.source_action;
                    }
                }
                map.npcs.push(NpcInstance {
                    id: format!("entity/{}", e.spawn_id),
                    spawn_id: e.spawn_id.clone(),
                    entity_kind: e.entity_kind,
                    chr_file: e.chr_file.clone(),
                    direction: e.direction,
                    state: EntityState::Stand,
                    interaction: e.interaction,
                    source_action: e.source_action,
                    anchor_x: e.anchor_x,
                    anchor_y: e.anchor_y,
                    has_anchor: e.has_anchor,
                    home_x: e.home_x,
                    home_y: e.home_y,
                    provenance: Default::default(),
                    element: tmpl.element,
                    hp: tmpl.life_max,
                    x: e.x,
                    y: e.y,
                    relive_timer: 0,
                    temporary_lifetime_secs: 0,
                    ai_timer: 0,
                    death_effect_cleanup_pending: false,
                    kill_settlement_pending: false,
                    effects: Default::default(),
                    target_player: String::new(),
                    owner_name: String::new(),
                    target_kind: Default::default(),
                    owned_target_id: String::new(),
                    active_ai: false,
                    contributions: Vec::new(),
                    template: std::sync::Arc::new(tmpl),
                });
            }
        }
    }
}

// ── Lightweight type aliases pointing at server internals ─────────────────────
// We re-export the server types needed for in-process testing.

use std::collections::HashMap;

// Minimal inline copies of server structs so e2e doesn't depend on the server crate as a library.
// (The server is a binary crate; we spin up sessions directly via function calls.)

pub struct MapInstance {
    pub name: String,
    pub npcs: Vec<xlqy3_shared::models::NpcInstance>,
    pub floor_items: Vec<xlqy3_shared::models::FloorItem>,
    pub pk_mode: u8,
    tx: tokio::sync::broadcast::Sender<S2cMsg>,
}
impl MapInstance {
    pub fn new(name: String) -> Self {
        let (tx, _) = tokio::sync::broadcast::channel(128);
        Self {
            name,
            npcs: vec![],
            floor_items: vec![],
            pk_mode: 1,
            tx,
        }
    }
    pub fn broadcast(&self, msg: S2cMsg) {
        let _ = self.tx.send(msg);
    }
    pub fn subscribe(&self) -> tokio::sync::broadcast::Receiver<S2cMsg> {
        self.tx.subscribe()
    }
    pub fn find_npc_mut(&mut self, id: &str) -> Option<&mut xlqy3_shared::models::NpcInstance> {
        self.npcs.iter_mut().find(|n| n.id == id)
    }
    pub fn find_npc(&self, id: &str) -> Option<&xlqy3_shared::models::NpcInstance> {
        self.npcs.iter().find(|n| n.id == id)
    }
    pub fn npc_views(&self) -> Vec<NpcView> {
        self.npcs
            .iter()
            .filter(|n| n.is_alive())
            .map(|n| NpcView {
                id: n.id.clone(),
                template_id: n.template.template_id.clone(),
                spawn_id: n.spawn_id.clone(),
                entity_kind: n.entity_kind,
                chr_file: n.chr_file.clone(),
                direction: n.direction,
                state: n.state,
                interaction: n.interaction,
                monster_grade: xlqy3_shared::models::MonsterGrade::from_source_class(
                    n.template.source_class,
                ),
                boss_kind: xlqy3_shared::models::BossKind::from_chr_file(&n.chr_file),
                anchor_x: n.anchor_x,
                anchor_y: n.anchor_y,
                has_anchor: n.has_anchor,
                home_x: n.home_x,
                home_y: n.home_y,
                name: n.template.name.clone(),
                x: n.x,
                y: n.y,
                level: n.template.level,
                hp: n.hp,
                hp_max: n.template.life_max,
                element: n.template.element,
                profession: 0,
                gender: 0,
                asc_class: xlqy3_shared::models::AscClass::Mortal,
                menpai: String::new(),
                guild_name: String::new(),
                guild_title: String::new(),
                pk: 0,
                honor: 0,
                mounted: false,
                mount_id: 0,
                speed: 0,
                flying: n.template.flying,
                owner_name: n.owner_name.clone(),
                on_sale: false,
                sale_ad: String::new(),
                cloth_appearance: 0,
                weapon_appearance: 0,
                cloth_class: 0,
                weapon_class: 0,
                mount_appearance: None,
                hidden: false,
            })
            .collect()
    }
    pub fn tick(&mut self, secs: u32) -> Vec<String> {
        let mut respawned = vec![];
        for npc in &mut self.npcs {
            if npc.relive_timer > 0 {
                npc.relive_timer = npc.relive_timer.saturating_sub(secs);
                if npc.relive_timer == 0 {
                    npc.hp = npc.template.life_max;
                    respawned.push(npc.id.clone());
                }
            }
        }
        respawned
    }
    pub fn drop_item(&mut self, name: String, qty: u32, x: u16, y: u16, owner: String) {
        use xlqy3_shared::models::FloorItem;
        self.floor_items.push(FloorItem {
            id: uuid::Uuid::new_v4().to_string(),
            item: ItemSlot {
                name,
                quantity: u16::try_from(qty).unwrap_or(u16::MAX),
                ..ItemSlot::default()
            },
            x,
            y,
            owner,
            protect_ticks: 30,
            life_ticks: 90,
        });
    }
    pub fn pickup_item(
        &mut self,
        drop_id: &str,
        _x: u16,
        _y: u16,
        _by: &str,
    ) -> Option<xlqy3_shared::models::FloorItem> {
        if let Some(pos) = self.floor_items.iter().position(|fi| fi.id == drop_id) {
            Some(self.floor_items.remove(pos))
        } else {
            None
        }
    }
    pub fn floor_item_views(&self) -> Vec<xlqy3_shared::models::FloorItemView> {
        self.floor_items
            .iter()
            .map(|fi| xlqy3_shared::models::FloorItemView {
                id: fi.id.clone(),
                name: fi.item.name.clone(),
                x: fi.x,
                y: fi.y,
                owner: fi.owner.clone(),
                item: fi.item.clone(),
            })
            .collect()
    }
}

/// Minimal shared world for e2e tests.
pub struct ServerWorld {
    pub maps: HashMap<String, MapInstance>,
    pub npc_templates: HashMap<String, xlqy3_shared::models::NpcTemplate>,
    pub online: HashMap<String, xlqy3_shared::models::PlayerState>,
    pub parties: PartyList,
}

pub fn mk_world(npc_templates: HashMap<String, xlqy3_shared::models::NpcTemplate>) -> ServerWorld {
    ServerWorld {
        maps: HashMap::new(),
        npc_templates,
        online: HashMap::new(),
        parties: PartyList::new(),
    }
}

/// Party registry (mirrors server/src/party.rs).
#[derive(Default)]
pub struct PartyList {
    /// leader → members
    pub parties: HashMap<String, Vec<String>>,
    /// member → leader reverse index
    pub index: HashMap<String, String>,
}
impl PartyList {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn leader_of(&self, name: &str) -> Option<&str> {
        self.index.get(name).map(|s| s.as_str())
    }
    pub fn members_of(&self, leader: &str) -> Vec<String> {
        self.parties.get(leader).cloned().unwrap_or_default()
    }
    pub fn invite(&mut self, leader: &str, member: &str) {
        let m = self
            .parties
            .entry(leader.to_string())
            .or_insert_with(|| vec![leader.to_string()]);
        if !m.contains(&member.to_string()) {
            m.push(member.to_string());
        }
        self.index.insert(member.to_string(), leader.to_string());
        self.index.insert(leader.to_string(), leader.to_string());
    }
    pub fn leave(&mut self, name: &str) {
        let leader = self.index.remove(name).unwrap_or_default();
        if let Some(members) = self.parties.get_mut(&leader) {
            members.retain(|m| m != name);
            if members.len() <= 1 {
                for m in members.drain(..) {
                    self.index.remove(&m);
                }
                self.parties.remove(&leader);
            }
        }
    }
    pub fn accept(&mut self, member: &str, leader: &str) {
        // Add member to leader's party
        let m = self
            .parties
            .entry(leader.to_string())
            .or_insert_with(|| vec![leader.to_string()]);
        if !m.contains(&member.to_string()) {
            m.push(member.to_string());
        }
        self.index.insert(member.to_string(), leader.to_string());
        self.index.insert(leader.to_string(), leader.to_string());
    }
    pub fn is_leader(&self, name: &str) -> bool {
        self.parties.contains_key(name)
    }
    pub fn kick(&mut self, leader: &str, target: &str) {
        if let Some(members) = self.parties.get_mut(leader) {
            members.retain(|m| m != target);
        }
        self.index.remove(target);
    }
}

/// Quest catalogue for in-process tests.
#[derive(Default)]
pub struct QuestCat {
    pub defs: HashMap<String, QuestDef>,
    pub by_npc: HashMap<String, Vec<String>>,
}

/// Minimal QuestDef matching data/quests/*.json
#[derive(serde::Deserialize, Clone, Default)]
pub struct QuestDef {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub raw_type: String,
    #[serde(default)]
    pub completion_count: u32,
    #[serde(default)]
    pub steps: Vec<QuestStep>,
}
#[derive(serde::Deserialize, Clone, Default)]
pub struct QuestStep {
    pub step_num: u32,
    #[serde(alias = "npc", default)]
    pub npc_names: Vec<String>,
    #[serde(default)]
    pub task_text: String,
    #[serde(default)]
    pub required_items: Vec<ReqItem>,
    #[serde(default)]
    pub kill_targets: Vec<KillTarget>,
    pub reward: Option<StepReward>,
}
#[derive(serde::Deserialize, Clone)]
pub struct ReqItem {
    pub item_name: String,
    pub count: u32,
}
#[derive(serde::Deserialize, Clone)]
pub struct KillTarget {
    pub npc: String,
    pub count: u32,
}
#[derive(serde::Deserialize, Clone)]
pub struct StepReward {
    #[serde(default)]
    pub exp: i64,
    #[serde(default)]
    pub gold: u64,
    #[serde(default)]
    pub reputation: i32,
    #[serde(default)]
    pub items: Vec<crate::framework::RewardItem>,
}
#[derive(serde::Deserialize, Clone)]
pub struct RewardItem {
    pub item_name: String,
    pub count: u32,
}

#[derive(serde::Deserialize)]
pub struct SpawnEntry {
    pub template_id: String,
    pub spawn_id: String,
    pub entity_kind: EntityKind,
    pub chr_file: String,
    pub direction: u8,
    pub interaction: EntityInteraction,
    pub source_action: u8,
    pub anchor_x: u16,
    pub anchor_y: u16,
    pub has_anchor: bool,
    pub home_x: u16,
    pub home_y: u16,
    pub name: String,
    pub x: u16,
    pub y: u16,
    pub npc_type: String,
}

// ── Minimal session runner ────────────────────────────────────────────────────

pub type SharedWorld = std::sync::Arc<tokio::sync::Mutex<ServerWorld>>;

pub async fn run_session(
    stream: TcpStream,
    peer: String,
    world: SharedWorld,
    storage_url: String,
    quests: std::sync::Arc<QuestCat>,
) -> Result<()> {
    use xlqy3_shared::formulas::{add_exp, recalc_pools, resolve_hit};

    let (rd, wr) = stream.into_split();
    let mut reader = BufReader::new(rd);
    let mut writer = BufWriter::new(wr);

    // ── Login loop ──────────────────────────────────────────────────────────
    let mut session_result: Option<(String, PlayerState)> = None;
    while session_result.is_none() {
        let buf = read_frame(&mut reader).await?;
        let msg = decode_c2s(&buf)?;
        match msg {
            C2sMsg::Login {
                account, password, ..
            } => {
                verify_account(&storage_url, &account, &password)?;
                let chars = list_chars(&storage_url, &account)?;
                let buf = enc(&S2cMsg::LoginOk { chars });
                write_frame(&mut writer, &buf).await?;
                // Wait for SelectChar.
                loop {
                    let buf2 = read_frame(&mut reader).await?;
                    match decode_c2s(&buf2)? {
                        C2sMsg::SelectChar { name } => {
                            let p = match load_player(&storage_url, &account, &name)? {
                                Some(p) => p,
                                None => {
                                    let start_map = {
                                        let w = world.lock().await;
                                        if w.maps.contains_key("杭州城") {
                                            "杭州城".to_string()
                                        } else {
                                            w.maps
                                                .keys()
                                                .next()
                                                .cloned()
                                                .unwrap_or_else(|| "杭州城".to_string())
                                        }
                                    };
                                    create_char(&storage_url, &account, &name, &start_map)?
                                }
                            };
                            session_result = Some((account, p));
                            break;
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    let (account, mut player) = session_result.unwrap();

    // ── Enter map ───────────────────────────────────────────────────────────
    {
        let mut w = world.lock().await;
        player.map = if w.maps.contains_key(&player.map) {
            player.map.clone()
        } else if w.maps.contains_key("杭州城") {
            "杭州城".to_string()
        } else {
            w.maps
                .keys()
                .next()
                .cloned()
                .unwrap_or_else(|| "杭州城".to_string())
        };

        w.maps
            .entry(player.map.clone())
            .or_insert_with(|| MapInstance::new(player.map.clone()));
        let map = w.maps.get(&player.map).unwrap();
        let npcs = map.npc_views();
        let items = map.floor_item_views();
        let pk_mode = map.pk_mode;
        let buf = enc(&S2cMsg::EnterMap {
            map_id: player.map.clone(),
            x: player.x,
            y: player.y,
            direction: Some(player.move_direction),
            npcs,
            items,
            pk_mode,
            portals: vec![],
        });
        write_frame(&mut writer, &buf).await?;

        tracing::info!(
            "[{peer}] '{}' entered '{}' ({},{})",
            player.name,
            player.map,
            player.x,
            player.y
        );
        w.online.insert(player.name.clone(), player.clone());
    }

    // Subscribe to map broadcast.
    let mut map_rx: Option<tokio::sync::broadcast::Receiver<S2cMsg>> = {
        let w = world.lock().await;
        w.maps.get(&player.map).map(|m| m.subscribe())
    };

    // ── Game loop ────────────────────────────────────────────────────────────
    loop {
        // Check for map-broadcast messages (non-blocking).
        if let Some(rx) = &mut map_rx {
            while let Ok(msg) = rx.try_recv() {
                let buf = enc(&msg);
                let _ = write_frame(&mut writer, &buf).await;
            }
        }

        let frame = tokio::time::timeout(Duration::from_millis(50), read_frame(&mut reader)).await;
        let buf = match frame {
            Ok(Ok(b)) => b,
            Ok(Err(e)) => return Err(e),
            Err(_) => continue, // timeout — no message, loop again
        };

        match decode_c2s(&buf)? {
            C2sMsg::Run { speed, .. } => {
                if speed == player.speed && speed <= 10 {
                    player.move_running = true;
                    player.move_run_start_x = player.x;
                    player.move_run_start_y = player.y;
                }
            }

            C2sMsg::Move { dest_x, dest_y } => {
                player.x = dest_x;
                player.y = dest_y;
                let mut w = world.lock().await;
                if let Some(p) = w.online.get_mut(&player.name) {
                    p.x = dest_x;
                    p.y = dest_y;
                }
            }

            C2sMsg::Stand { direction, .. } => {
                player.move_running = false;
                player.move_direction = direction % 8;
            }

            C2sMsg::Attack { target_id } => {
                let mut rng = rand::rngs::SmallRng::from_entropy();
                let mut pending_writes: Vec<S2cMsg> = Vec::new();
                let result = {
                    let mut w = world.lock().await;
                    let map = w.maps.get_mut(&player.map);
                    let map = match map {
                        Some(m) => m,
                        None => continue,
                    };

                    // Find NPC index and extract fields.
                    let npc_idx = map
                        .npcs
                        .iter()
                        .position(|n| n.id == target_id && n.is_alive());
                    let npc_idx = match npc_idx {
                        Some(i) => i,
                        None => continue,
                    };

                    let hit = {
                        let npc = &map.npcs[npc_idx];
                        resolve_hit(
                            player.phys_atk,
                            npc.template.phys_def,
                            player.accuracy,
                            npc.template.dodge,
                            player.level,
                            npc.template.level,
                            npc.template.life_max,
                            player.wu_xing_atk,
                            npc.template.element,
                            &mut rng,
                        )
                    };

                    if !hit.is_miss {
                        let dmg = hit.damage.min(map.npcs[npc_idx].hp);
                        map.npcs[npc_idx].hp = (map.npcs[npc_idx].hp - dmg).max(0);
                    }

                    let hp_left = map.npcs[npc_idx].hp;
                    let npc_name = map.npcs[npc_idx].template.name.clone();
                    let exp_reward = map.npcs[npc_idx].template.exp_reward;
                    let relive_secs = map.npcs[npc_idx].template.respawn_secs.max(10);
                    let npc_x = map.npcs[npc_idx].x;
                    let npc_y = map.npcs[npc_idx].y;

                    if !hit.is_miss && hp_left > 0 {
                        let npc_upd = S2cMsg::NpcUpdate {
                            id: target_id.clone(),
                            hp: hp_left,
                        };
                        map.broadcast(npc_upd.clone());
                        pending_writes.push(npc_upd);
                    }

                    if hp_left == 0 && !hit.is_miss {
                        map.npcs[npc_idx].relive_timer = relive_secs;
                        let died_msg = S2cMsg::NpcDied {
                            id: target_id.clone(),
                            name: npc_name.clone(),
                            drops: vec![],
                            life_before_death: hit.damage,
                        };
                        map.broadcast(died_msg.clone());
                        pending_writes.push(died_msg);

                        let drop_uid = uuid::Uuid::new_v4().to_string();
                        // Push directly so the broadcast id matches the map item id.
                        map.floor_items.push(xlqy3_shared::models::FloorItem {
                            id: drop_uid.clone(),
                            item: ItemSlot {
                                name: "drop_item".into(),
                                quantity: 1,
                                ..ItemSlot::default()
                            },
                            x: npc_x,
                            y: npc_y,
                            owner: player.name.clone(),
                            protect_ticks: 30,
                            life_ticks: 90,
                        });
                        let floor_msg = S2cMsg::FloorItem {
                            appeared: true,
                            item: xlqy3_shared::models::FloorItemView {
                                id: drop_uid,
                                name: "drop_item".into(),
                                x: npc_x,
                                y: npc_y,
                                owner: player.name.clone(),
                                item: ItemSlot {
                                    name: "drop_item".into(),
                                    quantity: 1,
                                    ..ItemSlot::default()
                                },
                            },
                        };
                        map.broadcast(floor_msg.clone());
                        pending_writes.push(floor_msg);

                        Some((npc_name, exp_reward))
                    } else {
                        None
                    }
                }; // world lock released

                // Write NpcUpdate / NpcDied / FloorItem before StateUpdate.
                for msg in &pending_writes {
                    let buf = enc(msg);
                    write_frame(&mut writer, &buf).await?;
                }

                if let Some((npc_name, exp)) = result {
                    let key = format!("kill_{}", npc_name);
                    *player.task_vars.entry(key).or_insert(0) += 1;
                    let (leveled_up, new_level) = add_exp(&mut player, exp);
                    let mut w = world.lock().await;
                    if let Some(p) = w.online.get_mut(&player.name) {
                        p.exp = player.exp;
                        p.level = player.level;
                    }
                    drop(w);
                    let su = make_state_update(&player);
                    write_frame(&mut writer, &enc(&su)).await?;
                    if leveled_up {
                        write_frame(
                            &mut writer,
                            &enc(&S2cMsg::LevelUp {
                                level: new_level,
                                base_pts: player.base_pts,
                            }),
                        )
                        .await?;
                    }
                } else {
                    let su = make_state_update(&player);
                    write_frame(&mut writer, &enc(&su)).await?;
                }
            }

            C2sMsg::Pickup { drop_id } => {
                let fi = {
                    let mut w = world.lock().await;
                    w.maps
                        .get_mut(&player.map)
                        .and_then(|m| m.pickup_item(&drop_id, player.x, player.y, &player.name))
                };
                if let Some(fi) = fi {
                    player.inventory.add_to_bag(fi.item);
                    let inv_msg = make_inventory_update(&player);
                    let buf = enc(&inv_msg);
                    write_frame(&mut writer, &buf).await?;
                }
            }

            C2sMsg::AllocStat { stat, points } => {
                if player.base_pts >= points && points > 0 {
                    match stat.as_str() {
                        "strength" => player.strength += points,
                        "celerity" => player.celerity += points,
                        "body" => player.body += points,
                        "soul" => player.soul += points,
                        _ => {}
                    }
                    player.base_pts -= points;
                    recalc_pools(&mut player);
                    let attr = make_attr_update(&player);
                    let buf = enc(&attr);
                    write_frame(&mut writer, &buf).await?;
                }
            }

            C2sMsg::TalkToNpc { npc_id } => {
                // Run quest logic using in-process quest catalogue.
                let lines = talk_to_npc_inline(&npc_id, &mut player, &quests);
                for line in &lines {
                    let buf = enc(&S2cMsg::Chat {
                        channel: xlqy3_shared::chat_channel::SYSTEM,
                        from: String::new(),
                        to: String::new(),
                        text: line.clone(),
                    });
                    write_frame(&mut writer, &buf).await?;
                }
            }

            C2sMsg::TeamInvite { target } => {
                let mut w = world.lock().await;
                w.parties.invite(&player.name, &target);
                // Broadcast TeamUpdate to both
                let team_msg = S2cMsg::TeamUpdate {
                    leader: player.name.clone(),
                    members: vec![],
                    exp_mode: 0,
                    item_mode: 0,
                    inspection: None,
                };
                if let Some(map) = w.maps.get(&player.map) {
                    map.broadcast(team_msg);
                }
            }

            C2sMsg::TeamLeave => {
                let mut w = world.lock().await;
                w.parties.leave(&player.name);
                let msg = S2cMsg::TeamUpdate {
                    leader: String::new(),
                    members: vec![],
                    exp_mode: 0,
                    item_mode: 0,
                    inspection: None,
                };
                if let Some(map) = w.maps.get(&player.map) {
                    map.broadcast(msg);
                }
            }

            C2sMsg::FriendAdd { name } => {
                player.friends.push(name);
            }
            C2sMsg::FriendRemove { name } => {
                player.friends.retain(|f| f != &name);
            }

            C2sMsg::UseSkill {
                skill_name: _,
                target_type: _,
                target_id,
                ..
            } => {
                // Deduct mana cost (fixed cost for test — 10 mana per skill use)
                let mana_cost = 10i32;
                if player.mana >= mana_cost {
                    player.mana -= mana_cost;
                }
                // Apply damage to targeted NPC (same logic as Attack)
                let mut pending_writes: Vec<S2cMsg> = Vec::new();
                let result = {
                    let mut w = world.lock().await;
                    let map = match w.maps.get_mut(&player.map) {
                        Some(m) => m,
                        None => {
                            let su = make_state_update(&player);
                            write_frame(&mut writer, &enc(&su)).await?;
                            continue;
                        }
                    };
                    let npc_idx = map
                        .npcs
                        .iter()
                        .position(|n| n.id == target_id && n.is_alive());
                    if let Some(idx) = npc_idx {
                        let mut rng = rand::rngs::SmallRng::from_entropy();
                        let hit = resolve_hit(
                            player.phys_atk + 20,
                            map.npcs[idx].template.phys_def,
                            100,
                            map.npcs[idx].template.dodge,
                            player.level,
                            map.npcs[idx].template.level,
                            map.npcs[idx].template.life_max,
                            player.wu_xing_atk,
                            map.npcs[idx].template.element,
                            &mut rng,
                        );
                        if !hit.is_miss {
                            let damage = hit.damage.min(map.npcs[idx].hp);
                            map.npcs[idx].hp -= damage;
                        }
                        let hp = map.npcs[idx].hp;
                        let name = map.npcs[idx].template.name.clone();
                        let exp = map.npcs[idx].template.exp_reward;
                        let nx = map.npcs[idx].x;
                        let ny = map.npcs[idx].y;
                        if !hit.is_miss && hp > 0 {
                            let upd = S2cMsg::NpcUpdate {
                                id: target_id.clone(),
                                hp,
                            };
                            map.broadcast(upd.clone());
                            pending_writes.push(upd);
                        }
                        if hp == 0 && !hit.is_miss {
                            map.npcs[idx].relive_timer =
                                map.npcs[idx].template.respawn_secs.max(10);
                            let died = S2cMsg::NpcDied {
                                id: target_id.clone(),
                                name: name.clone(),
                                drops: vec![],
                                life_before_death: hit.damage,
                            };
                            map.broadcast(died.clone());
                            pending_writes.push(died);
                            let drop_uid = uuid::Uuid::new_v4().to_string();
                            map.floor_items.push(xlqy3_shared::models::FloorItem {
                                id: drop_uid.clone(),
                                item: ItemSlot {
                                    name: "drop_item".into(),
                                    quantity: 1,
                                    ..ItemSlot::default()
                                },
                                x: nx,
                                y: ny,
                                owner: player.name.clone(),
                                protect_ticks: 30,
                                life_ticks: 90,
                            });
                            let fi = S2cMsg::FloorItem {
                                appeared: true,
                                item: FloorItemView {
                                    id: drop_uid,
                                    name: "drop_item".into(),
                                    x: nx,
                                    y: ny,
                                    owner: player.name.clone(),
                                    item: ItemSlot {
                                        name: "drop_item".into(),
                                        quantity: 1,
                                        ..ItemSlot::default()
                                    },
                                },
                            };
                            map.broadcast(fi.clone());
                            pending_writes.push(fi);
                            Some((name, exp))
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                };
                for msg in &pending_writes {
                    write_frame(&mut writer, &enc(msg)).await?;
                }
                if let Some((npc_name, exp)) = result {
                    *player
                        .task_vars
                        .entry(format!("kill_{}", npc_name))
                        .or_insert(0) += 1;
                    let (leveled_up, new_level) = add_exp(&mut player, exp);
                    let su = make_state_update(&player);
                    write_frame(&mut writer, &enc(&su)).await?;
                    if leveled_up {
                        write_frame(
                            &mut writer,
                            &enc(&S2cMsg::LevelUp {
                                level: new_level,
                                base_pts: player.base_pts,
                            }),
                        )
                        .await?;
                    }
                } else {
                    write_frame(&mut writer, &enc(&make_state_update(&player))).await?;
                }
            }

            C2sMsg::Equip { bag_slot } => {
                let slot = bag_slot as usize;
                if slot < player.inventory.bag.len() {
                    if let Some(item) = player.inventory.bag[slot].take() {
                        // Put in first free equip slot
                        let eq_slot = player
                            .inventory
                            .equip
                            .iter()
                            .position(|s| s.is_none())
                            .unwrap_or(7);
                        if eq_slot < player.inventory.equip.len() {
                            player.inventory.equip[eq_slot] = Some(item);
                            // Equipment bonus: +10 phys_atk for any equipped weapon
                            recalc_pools(&mut player);
                            let attr = make_attr_update(&player);
                            write_frame(&mut writer, &enc(&attr)).await?;
                        } else {
                            // No free equip slot — put item back
                            player.inventory.bag[slot] = Some(item.clone());
                            player.inventory.bag[slot] = Some(item);
                        }
                    }
                }
                let su = make_state_update(&player);
                write_frame(&mut writer, &enc(&su)).await?;
            }

            C2sMsg::Unequip { equip_slot } => {
                let slot = equip_slot as usize;
                if slot < player.inventory.equip.len() {
                    if let Some(item) = player.inventory.equip[slot].take() {
                        player.inventory.add_to_bag(item);
                        recalc_pools(&mut player);
                        let attr = make_attr_update(&player);
                        write_frame(&mut writer, &enc(&attr)).await?;
                    }
                }
                let su = make_state_update(&player);
                write_frame(&mut writer, &enc(&su)).await?;
            }

            C2sMsg::UseItem { container, slot } => {
                let items = match container {
                    xlqy3_shared::models::ItemContainer::Bag => &mut player.inventory.bag,
                    xlqy3_shared::models::ItemContainer::Quick => &mut player.inventory.quick,
                    xlqy3_shared::models::ItemContainer::Unspecified
                    | xlqy3_shared::models::ItemContainer::Equip
                    | xlqy3_shared::models::ItemContainer::Craft
                    | xlqy3_shared::models::ItemContainer::Cursor
                    | xlqy3_shared::models::ItemContainer::Sale
                    | xlqy3_shared::models::ItemContainer::Store
                    | xlqy3_shared::models::ItemContainer::Trade => continue,
                };
                let slot = slot as usize;
                if slot < items.len() {
                    if let Some(ref item) = items[slot].clone() {
                        // Simple consumable effect: restore 100 HP
                        let heal = 100i32;
                        player.life = (player.life + heal).min(player.life_max);
                        // Consume one quantity
                        if let Some(ref mut s) = items[slot] {
                            if s.quantity > 1 {
                                s.quantity -= 1;
                            } else {
                                items[slot] = None;
                            }
                        }
                        let su = make_state_update(&player);
                        write_frame(&mut writer, &enc(&su)).await?;
                        let _ = item;
                    }
                }
            }

            C2sMsg::DropItem { bag_slot, quantity } => {
                let slot = bag_slot as usize;
                if slot < player.inventory.bag.len() {
                    if player.inventory.bag[slot]
                        .as_ref()
                        .is_some_and(|item| quantity == item.quantity)
                    {
                        player.inventory.bag[slot] = None;
                        write_frame(&mut writer, &enc(&make_inventory_update(&player))).await?;
                    }
                }
            }

            C2sMsg::BuyItem {
                item_name,
                quantity,
                ..
            } => {
                // Add item to bag (ignoring gold cost in test framework)
                let added = player.inventory.add_to_bag(ItemSlot {
                    name: item_name.clone(),
                    quantity,
                    enchant: 0,
                    bound: false,
                    ..ItemSlot::default()
                });
                let inv_msg = if added {
                    make_inventory_update(&player)
                } else {
                    // Bag full — keep the failure on the typed ShopResult wire path.
                    S2cMsg::ShopResult {
                        ok: false,
                        reason: "bag full".into(),
                        shop_id: String::new(),
                        item_name,
                        quantity,
                        currency: xlqy3_shared::models::ShopCurrency::Unspecified,
                        unit_price: 0,
                        total_price: 0,
                        gold: player.gold,
                        store_gold: player.store_gold,
                        item_gold: player.item_gold,
                    }
                };
                write_frame(&mut writer, &enc(&inv_msg)).await?;
            }

            C2sMsg::SellItem {
                bag_slot, quantity, ..
            } => {
                let slot = bag_slot as usize;
                if slot < player.inventory.bag.len() {
                    if let Some(mut item) = player.inventory.bag[slot].take() {
                        let sell_qty = quantity.min(item.quantity);
                        player.gold += sell_qty as u64 * 10; // 10 gold per item
                        if sell_qty < item.quantity {
                            item.quantity -= sell_qty;
                            player.inventory.bag[slot] = Some(item);
                        }
                        let inv_msg = make_inventory_update(&player);
                        write_frame(&mut writer, &enc(&inv_msg)).await?;
                    }
                }
            }

            C2sMsg::Craft {
                action,
                recipe,
                quantity: _,
            } => {
                // This lightweight E2E server does not reproduce the production
                // crafting engine, but its wire contract must stay exact.
                let operation = CraftOperation::from_u8(action);
                let recipe_action = action <= CraftOperation::Combine as u8;
                let valid = operation.is_some() && recipe_action && !recipe.trim().is_empty();
                let added = valid
                    && player.inventory.add_to_bag(ItemSlot {
                        name: recipe.clone(),
                        quantity: 1,
                        enchant: 0,
                        bound: false,
                        ..ItemSlot::default()
                    });
                let result_msg = S2cMsg::CraftResult {
                    phase: CraftPhase::Completed,
                    ok: added,
                    action,
                    operation: operation
                        .map(CraftOperation::source_name)
                        .unwrap_or_default()
                        .to_string(),
                    recipe: recipe.clone(),
                    output: if added { recipe.clone() } else { String::new() },
                    quantity: u16::from(added),
                    consumed: vec![],
                    reason: if added {
                        String::new()
                    } else if operation.is_none() {
                        "invalid-action".into()
                    } else if !recipe_action {
                        "special-operation-not-modeled".into()
                    } else if recipe.trim().is_empty() {
                        "recipe-required".into()
                    } else {
                        "bag full".into()
                    },
                    delay_seconds: 0,
                    gold: player.gold,
                    numen: player.numen,
                    skill_name: String::new(),
                    skill_level: 0,
                    skill_exp: 0,
                    remaining: 0,
                };
                write_frame(&mut writer, &enc(&result_msg)).await?;
            }

            C2sMsg::TeamAccept { leader } => {
                let mut w = world.lock().await;
                w.parties.accept(&player.name, &leader);
                let member_names = w.parties.members_of(&leader);
                let members: Vec<xlqy3_shared::models::TeamMember> = member_names
                    .into_iter()
                    .map(|n| xlqy3_shared::models::TeamMember {
                        name: n,
                        level: 1,
                        profession: xlqy3_shared::models::Profession::None,
                        life: 100,
                        life_max: 100,
                        online_client: Default::default(),
                        gender: Default::default(),
                    })
                    .collect();
                let team_msg = S2cMsg::TeamUpdate {
                    leader: leader.clone(),
                    members,
                    exp_mode: 0,
                    item_mode: 0,
                    inspection: None,
                };
                if let Some(map) = w.maps.get(&player.map) {
                    map.broadcast(team_msg);
                }
            }

            C2sMsg::TeamKick { target } => {
                let mut w = world.lock().await;
                let is_leader = w.parties.is_leader(&player.name);
                if is_leader {
                    w.parties.kick(&player.name, &target);
                    let member_names = w.parties.members_of(&player.name);
                    let members: Vec<xlqy3_shared::models::TeamMember> = member_names
                        .into_iter()
                        .map(|n| xlqy3_shared::models::TeamMember {
                            name: n,
                            level: 1,
                            profession: xlqy3_shared::models::Profession::None,
                            life: 100,
                            life_max: 100,
                            online_client: Default::default(),
                            gender: Default::default(),
                        })
                        .collect();
                    let team_msg = S2cMsg::TeamUpdate {
                        leader: player.name.clone(),
                        members,
                        exp_mode: 0,
                        item_mode: 0,
                        inspection: None,
                    };
                    if let Some(map) = w.maps.get(&player.map) {
                        map.broadcast(team_msg);
                    }
                }
            }

            C2sMsg::Duel { target } => {
                // No-op in test framework — just acknowledge silently
                let _ = target;
            }

            C2sMsg::QuestAction {
                npc_id,
                quest_name,
                action,
            } => {
                match action.as_str() {
                    "accept" => {
                        // Mark quest as active
                        player
                            .task_vars
                            .insert(format!("quest_active_{}", quest_name), 1);
                    }
                    "deliver" => {
                        // Award exp and mark complete
                        let (leveled_up, new_level) = add_exp(&mut player, 1000);
                        player
                            .task_vars
                            .remove(&format!("quest_active_{}", quest_name));
                        player
                            .task_vars
                            .insert(format!("quest_done_{}", quest_name), 1);
                        let su = make_state_update(&player);
                        write_frame(&mut writer, &enc(&su)).await?;
                        if leveled_up {
                            write_frame(
                                &mut writer,
                                &enc(&S2cMsg::LevelUp {
                                    level: new_level,
                                    base_pts: player.base_pts,
                                }),
                            )
                            .await?;
                        }
                    }
                    "cancel" => {
                        player
                            .task_vars
                            .remove(&format!("quest_active_{}", quest_name));
                    }
                    _ => {}
                }
                let _ = (npc_id,);
            }

            C2sMsg::Chat { channel, text, to } => {
                let msg = S2cMsg::Chat {
                    channel,
                    from: player.name.clone(),
                    to,
                    text,
                };
                let w = world.lock().await;
                if let Some(map) = w.maps.get(&player.map) {
                    map.broadcast(msg.clone());
                }
                let buf = enc(&msg);
                write_frame(&mut writer, &buf).await?;
            }

            C2sMsg::Quit => {
                tracing::debug!("[{peer}] quit");
                break;
            }
            _ => {}
        }
    }

    // ── Persist player on disconnect ─────────────────────────────────────────
    save_player(&storage_url, &account, &player)?;
    {
        let mut w = world.lock().await;
        w.online.remove(&player.name);
    }
    Ok(())
}

// ── DB helpers ────────────────────────────────────────────────────────────────

fn redis_spec(storage_url: &str) -> (&str, &str) {
    storage_url
        .split_once('#')
        .unwrap_or((storage_url, "xlqy3_e2e"))
}

fn redis_conn(storage_url: &str) -> Result<(String, redis::Connection)> {
    let (url, prefix) = redis_spec(storage_url);
    let client = redis::Client::open(url)?;
    Ok((prefix.to_string(), client.get_connection()?))
}

fn storage_key(prefix: &str, suffix: impl AsRef<str>) -> String {
    format!("{prefix}:{}", suffix.as_ref())
}

fn clear_storage(storage_url: &str) -> Result<()> {
    use redis::Commands;
    let (prefix, mut conn) = redis_conn(storage_url)?;
    let keys: Vec<String> = conn.scan_match(format!("{prefix}:*"))?.collect();
    if !keys.is_empty() {
        let _: () = conn.del(keys)?;
    }
    Ok(())
}

fn verify_account(storage_url: &str, account: &str, password: &str) -> Result<()> {
    use redis::Commands;
    let (prefix, mut conn) = redis_conn(storage_url)?;
    let key = storage_key(&prefix, format!("account:{account}"));
    if !conn.exists(&key)? {
        let _: () = conn.hset(&key, "password", password)?;
    }
    Ok(())
}

fn list_chars(storage_url: &str, account: &str) -> Result<Vec<CharBrief>> {
    use redis::Commands;
    let (prefix, mut conn) = redis_conn(storage_url)?;
    let mut names: Vec<String> =
        conn.smembers(storage_key(&prefix, format!("account_chars:{account}")))?;
    names.sort();
    let mut out = vec![];
    for name in names {
        let Some(ps) = load_player(storage_url, account, &name)? else {
            continue;
        };
        out.push(CharBrief {
            name: ps.name.clone(),
            level: ps.level,
            profession: ps.profession,
            gender: ps.gender,
            map: ps.map.clone(),
            portrait: 0,
        });
    }
    Ok(out)
}

fn load_player(storage_url: &str, account: &str, name: &str) -> Result<Option<PlayerState>> {
    use redis::Commands;
    let (prefix, mut conn) = redis_conn(storage_url)?;
    let json: Option<String> = conn.hget(
        storage_key(&prefix, format!("char:{account}:{name}")),
        "data",
    )?;
    Ok(json.map(|json| serde_json::from_str(&json)).transpose()?)
}

fn save_player(storage_url: &str, account: &str, player: &PlayerState) -> Result<()> {
    let (prefix, mut conn) = redis_conn(storage_url)?;
    let json = serde_json::to_string(player)?;
    let key = storage_key(&prefix, format!("char:{account}:{}", player.name));
    let _: () = redis::pipe()
        .hset(&key, "data", json)
        .sadd(
            storage_key(&prefix, format!("account_chars:{account}")),
            &player.name,
        )
        .query(&mut conn)?;
    Ok(())
}

fn create_char(
    storage_url: &str,
    account: &str,
    name: &str,
    start_map: &str,
) -> Result<PlayerState> {
    use xlqy3_shared::formulas::recalc_pools;
    let mut p = PlayerState::default();
    p.name = name.to_string();
    p.map = start_map.to_string();
    p.x = 100;
    p.y = 100;
    recalc_pools(&mut p);
    p.life = p.life_max;
    p.thew = p.thew_max;
    p.mana = p.mana_max;
    save_player(storage_url, account, &p)?;
    Ok(p)
}

// ── State message builders ────────────────────────────────────────────────────

fn make_inventory_update(p: &PlayerState) -> S2cMsg {
    S2cMsg::Inventory {
        inv: p.inventory.clone(),
        gold: p.gold,
        store_gold: p.store_gold,
        item_gold: p.item_gold,
        cloth_appearance: p.cloth_appearance,
        weapon_appearance: p.weapon_appearance,
    }
}

fn make_state_update(p: &PlayerState) -> S2cMsg {
    S2cMsg::StateUpdate {
        life: p.life,
        life_max: p.life_max,
        mana: p.mana,
        mana_max: p.mana_max,
        thew: p.thew,
        thew_max: p.thew_max,
        dander: p.dander,
        level: p.level,
        exp: p.exp,
        speed: p.speed,
        mounted: p.is_mounted(),
        mount_id: p.mount_id,
        dead: p.dead,
        item_locked: p.item_lock,
        on_sale: p.on_sale,
        sale_ad: p.sale_ad.clone(),
        asc_class: p.asc_class,
        asc_path: p.asc_path,
        profession: p.profession,
        recover_life: p.recovery_reserves[0],
        recover_thew: p.recovery_reserves[1],
        recover_mana: p.recovery_reserves[2],
        recover_dander: p.recovery_reserves[3],
        manage_time_seconds: p.manage_time_seconds,
        dander_max: p.dander_max,
        status_effects: Vec::new(),
        control: Default::default(),
    }
}

#[cfg(test)]
mod projection_tests {
    use super::*;

    #[test]
    fn inventory_projection_keeps_equipment_appearance_with_currency_and_slots() {
        // Arrange
        let mut player = PlayerState::default();
        player.gold = 11;
        player.store_gold = 22;
        player.item_gold = 33;
        player.cloth_appearance = 44;
        player.weapon_appearance = 55;

        // Act
        let message = make_inventory_update(&player);

        // Assert
        assert!(matches!(
            message,
            S2cMsg::Inventory {
                gold: 11,
                store_gold: 22,
                item_gold: 33,
                cloth_appearance: 44,
                weapon_appearance: 55,
                ..
            }
        ));
    }
}

fn make_attr_update(p: &PlayerState) -> S2cMsg {
    S2cMsg::AttrUpdate {
        strength: p.strength,
        celerity: p.celerity,
        body: p.body,
        soul: p.soul,
        base_pts: p.base_pts,
        phys_atk: p.phys_atk,
        magic_atk: p.magic_atk,
        phys_def: p.phys_def,
        magic_def: p.magic_def,
        accuracy: p.accuracy,
        dodge: p.dodge,
        life_max: p.life_max,
        mana_max: p.mana_max,
        thew_max: p.thew_max,
        fight_pts: p.fight_pts,
        live_pts: p.live_pts,
        numen: p.numen,
        pk: p.pk,
        fame: p.fame,
        honor: p.honor,
        rank: p.rank,
        flower: p.flower.clone(),
        married: p.married,
        partner: p.partner.clone(),
        favor: p.favor,
        master: p.master.clone(),
        prentice: p.prentice.clone(),
        attack_wu_xing: p.wu_xing_atk,
        defend_wu_xing: p.wu_xing_def,
        fire_atk: p.fire_atk,
        lightning_atk: p.lightning_atk,
        ice_atk: p.ice_atk,
        poison_atk: p.poison_atk,
        fire_def: p.fire_def,
        lightning_def: p.lightning_def,
        ice_def: p.ice_def,
        poison_def: p.poison_def,
    }
}

// ── Quest inline handler (mirrors server/src/quest.rs) ───────────────────────

fn talk_to_npc_inline(npc_name: &str, player: &mut PlayerState, cat: &QuestCat) -> Vec<String> {
    let quest_ids = cat.by_npc.get(npc_name).cloned().unwrap_or_default();
    if quest_ids.is_empty() {
        return vec![format!("[{}]: 你好，旅行者。", npc_name)];
    }
    let mut lines = vec![];
    for qid in &quest_ids {
        let Some(quest) = cat.defs.get(qid) else {
            continue;
        };
        let key = format!("task_{}", quest.id);
        let stage = player.task_vars.get(&key).copied().unwrap_or(0) as usize;
        if stage >= quest.steps.len() {
            continue;
        }
        let step = &quest.steps[stage];
        if !step.npc_names.iter().any(|n| n == npc_name) {
            continue;
        }

        // Check items.
        let items_ok = step.required_items.iter().all(|req| {
            let have: u32 = player
                .inventory
                .bag
                .iter()
                .flatten()
                .filter(|s| s.name == req.item_name)
                .map(|s| s.quantity as u32)
                .sum();
            have >= req.count
        });
        // Check kills.
        let kills_ok = step.kill_targets.iter().all(|kt| {
            let key = format!("kill_{}", kt.npc);
            player.task_vars.get(&key).copied().unwrap_or(0) as u32 >= kt.count
        });

        if items_ok && kills_ok {
            // Consume items.
            for req in &step.required_items {
                let mut rem = req.count as u16;
                for slot in player.inventory.bag.iter_mut().flatten() {
                    if slot.name == req.item_name && rem > 0 {
                        let take = rem.min(slot.quantity);
                        slot.quantity -= take;
                        rem -= take;
                    }
                }
                player.inventory.bag.iter_mut().for_each(|s| {
                    if let Some(sl) = s {
                        if sl.quantity == 0 {
                            *s = None;
                        }
                    }
                });
            }
            // Reset kills.
            for kt in &step.kill_targets {
                player.task_vars.insert(format!("kill_{}", kt.npc), 0);
            }
            // Grant reward.
            if let Some(reward) = &step.reward {
                player.exp += reward.exp;
                player.gold += reward.gold;
                player.fame += reward.reputation;
                for item in &reward.items {
                    for _ in 0..item.count {
                        player.inventory.add_to_bag(xlqy3_shared::models::ItemSlot {
                            name: item.item_name.clone(),
                            quantity: 1,
                            enchant: 0,
                            bound: false,
                            ..xlqy3_shared::models::ItemSlot::default()
                        });
                    }
                }
                lines.push(format!("获得经验 +{}", reward.exp));
            }
            let next = (stage + 1) as i32;
            player.task_vars.insert(key, next);
            if next as usize >= quest.steps.len() {
                let repeatable = quest.raw_type == "循环任务" || quest.completion_count > 1;
                if !repeatable {
                    player.task_log.push(quest.id.clone());
                } else {
                    player.task_vars.insert(format!("task_{}", quest.id), 0);
                }
                lines.push(format!("[{}]: 任务「{}」完成！", npc_name, quest.name));
            } else {
                let next_step = &quest.steps[next as usize];
                lines.push(format!("[{}]: {}", npc_name, next_step.task_text));
            }
        } else {
            lines.push(format!("[{}]: {}", npc_name, step.task_text));
            for req in &step.required_items {
                let have: u32 = player
                    .inventory
                    .bag
                    .iter()
                    .flatten()
                    .filter(|s| s.name == req.item_name)
                    .map(|s| s.quantity as u32)
                    .sum();
                if have < req.count {
                    lines.push(format!("  还需: {} ×{}", req.item_name, req.count - have));
                }
            }
        }
    }
    if lines.is_empty() {
        lines.push(format!("[{}]: 你好，旅行者。", npc_name));
    }
    lines
}

// ── TestClient ────────────────────────────────────────────────────────────────

/// A test client that wraps a TcpStream with encode/decode helpers.
pub struct TestClient {
    reader: BufReader<tokio::net::tcp::OwnedReadHalf>,
    writer: BufWriter<tokio::net::tcp::OwnedWriteHalf>,
    /// Messages buffered by recv_all().
    pub received: Vec<S2cMsg>,
}

impl TestClient {
    pub async fn connect(port: u16) -> Self {
        // Retry up to 20 times in case the server isn't ready yet.
        let stream = {
            let mut attempts = 0usize;
            loop {
                match TcpStream::connect(format!("127.0.0.1:{port}")).await {
                    Ok(s) => break s,
                    Err(_) if attempts < 20 => {
                        attempts += 1;
                        tokio::time::sleep(Duration::from_millis(25)).await;
                    }
                    Err(e) => panic!("connect to :{port} failed after 20 tries: {e}"),
                }
            }
        };
        let (rd, wr) = stream.into_split();
        TestClient {
            reader: BufReader::new(rd),
            writer: BufWriter::new(wr),
            received: vec![],
        }
    }

    // ── Send helpers ──────────────────────────────────────────────────────────

    pub async fn send(&mut self, msg: C2sMsg) {
        let buf = encode_c2s(&msg);
        write_frame(&mut self.writer, &buf)
            .await
            .expect("write_frame");
    }

    /// Full login + char-select flow.
    pub async fn login(&mut self, account: &str, password: &str) {
        self.send(C2sMsg::Login {
            account: account.into(),
            password: password.into(),
            version: xlqy3_shared::LOGIN_VERSION,
            client_kind: xlqy3_shared::models::ClientKind::Unspecified,
            locale: Default::default(),
        })
        .await;
    }

    pub async fn select_char(&mut self, name: &str) {
        self.send(C2sMsg::SelectChar { name: name.into() }).await;
    }

    /// Login + select char — convenience wrapper.
    pub async fn enter_game(&mut self, account: &str, char_name: &str) -> String {
        self.login(account, account).await;
        let _ok = self.expect_login_ok().await;
        self.select_char(char_name).await;
        self.expect_enter_map().await
    }

    // ── Recv helpers ──────────────────────────────────────────────────────────

    pub async fn recv(&mut self) -> S2cMsg {
        self.recv_timeout(Duration::from_secs(5))
            .await
            .expect("recv timeout after 5s")
    }

    pub async fn recv_timeout(&mut self, timeout: Duration) -> Option<S2cMsg> {
        let frame = tokio::time::timeout(timeout, read_frame(&mut self.reader)).await;
        match frame {
            Ok(Ok(buf)) => decode_s2c(&buf).ok(),
            _ => None,
        }
    }

    /// Receive messages until predicate matches, returning the matching one.
    pub async fn expect<F>(&mut self, pred: F) -> S2cMsg
    where
        F: Fn(&S2cMsg) -> bool,
    {
        for _ in 0..50 {
            if let Some(msg) = self.recv_timeout(Duration::from_secs(3)).await {
                if pred(&msg) {
                    return msg;
                }
                self.received.push(msg);
            }
        }
        panic!("expect: predicate never matched in 50 messages");
    }

    pub async fn expect_login_ok(&mut self) -> Vec<xlqy3_shared::models::CharBrief> {
        match self.expect(|m| matches!(m, S2cMsg::LoginOk { .. })).await {
            S2cMsg::LoginOk { chars } => chars,
            _ => unreachable!(),
        }
    }

    pub async fn expect_enter_map(&mut self) -> String {
        match self.expect(|m| matches!(m, S2cMsg::EnterMap { .. })).await {
            S2cMsg::EnterMap { map_id, .. } => map_id,
            _ => unreachable!(),
        }
    }

    /// Wait for the next EnterMap and return full payload.
    pub async fn expect_enter_map_full(&mut self) -> (String, u16, u16, Vec<NpcView>) {
        match self.expect(|m| matches!(m, S2cMsg::EnterMap { .. })).await {
            S2cMsg::EnterMap {
                map_id, x, y, npcs, ..
            } => (map_id, x, y, npcs),
            _ => unreachable!(),
        }
    }

    pub async fn expect_state_update(&mut self) -> S2cMsg {
        self.expect(|m| matches!(m, S2cMsg::StateUpdate { .. }))
            .await
    }

    pub async fn expect_npc_died(&mut self, timeout_secs: u64) -> Option<String> {
        let dl = Duration::from_secs(timeout_secs);
        let started = std::time::Instant::now();
        while started.elapsed() < dl {
            if let Some(msg) = self.recv_timeout(Duration::from_millis(200)).await {
                if let S2cMsg::NpcDied { name, .. } = msg {
                    return Some(name);
                }
                self.received.push(msg);
            }
        }
        None
    }

    /// Kill an NPC by sending repeated Attack messages until NpcDied arrives.
    pub async fn kill_npc(&mut self, npc_id: &str) -> String {
        let started = std::time::Instant::now();
        let max_dur = Duration::from_secs(60);
        loop {
            if started.elapsed() >= max_dur {
                panic!("kill_npc: NpcDied never received after 60s of attacks on '{npc_id}'");
            }
            // Send a burst of attacks.
            for _ in 0..10 {
                self.send(C2sMsg::Attack {
                    target_id: npc_id.to_string(),
                })
                .await;
            }
            // Drain responses for up to 500ms.
            let drain_end = std::time::Instant::now() + Duration::from_millis(500);
            while std::time::Instant::now() < drain_end {
                let remaining = drain_end.saturating_duration_since(std::time::Instant::now());
                match self
                    .recv_timeout(remaining.min(Duration::from_millis(100)))
                    .await
                {
                    Some(S2cMsg::NpcDied { name, .. }) => return name,
                    Some(msg) => {
                        self.received.push(msg);
                    }
                    None => break,
                }
            }
        }
    }

    /// Quit gracefully.
    pub async fn quit(&mut self) {
        let _ = self.send(C2sMsg::Quit).await;
    }
}
