//! Shared session hooks exercised through the shipped WebSocket transport.
//!
//! Each test serves the real desktop-local router (`serve_unix_desktop`, the
//! Electron `--desktop-local --ws-unix-socket` path) over a private Unix
//! socket, logs in with binary FlatBuffers frames and drives
//! `ws::game_loop`. They regress the per-iteration hooks that once ran only
//! in the retired raw-TCP loop.

use super::serve_unix_desktop;
use crate::world::{NpcAggroHit, NpcAttackKind, SharedWorld, World};
use anyhow::{anyhow, bail, Context, Result};
use std::{
    collections::HashMap,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
    time::Duration,
};
use tokio::net::UnixStream;
use tokio_tungstenite::{client_async, tungstenite::Message};

#[path = "../../tests/support/engine_ws.rs"]
mod engine_ws;
use xlqy3_shared::{
    encode::{decode_s2c, encode_c2s, is_world_snapshot_frame},
    models::{
        C2sMsg, EntityState, ItemContainer, NpcTargetKind, NpcTemplate, PlayerState, S2cMsg,
        SkillPresentationKind,
    },
};

const MAP: &str = "聚气测试地图";
const POSITION: (u16, u16) = (320, 320);
const PASSWORD: &str = "loop-hooks-ws-test-password";
const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const ITEM_PREPARATION_PREFIX: &str = "item-prepare/";
const HITTER: &str = "聚气测试怪";
const CASTER: &str = "缚身测试怪";
/// Monster magic: 3 s 定身 plus a 2 s 减速 by two speed points.
const BINDING_SKILL: &str = "怪物/缚身减速咒";

fn binding_skill() -> crate::skills::SkillTemplate {
    crate::skills::SkillTemplate {
        id: BINDING_SKILL.into(),
        name: "缚身减速咒".into(),
        description: String::new(),
        profession: String::new(),
        school: String::new(),
        func: "6".into(),
        func_name: String::new(),
        kind: 0,
        target: String::new(),
        target_code: String::new(),
        wu_xing: "NONE".into(),
        req_profession: String::new(),
        max_level: 10,
        damage_cap: 0,
        damage_hits: 0,
        attack_range: 0,
        move_code: 0,
        move_type: String::new(),
        direction: 1,
        position: 0,
        follow: 0,
        cast_action: 0,
        appendable: 0,
        unlock: Default::default(),
        runtime_base: crate::skills::SkillLevel::default(),
        levels: vec![crate::skills::SkillLevel {
            effects: [("fixup".to_string(), 3), ("speed".to_string(), -2)]
                .into_iter()
                .collect(),
            timing: crate::skills::SkillTiming {
                duration: 2,
                ..Default::default()
            },
            ..Default::default()
        }],
        anim_timing: Default::default(),
        semantic: Default::default(),
    }
}

pub(super) type Ws = engine_ws::EngineWs<UnixStream>;

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

fn load_items() -> crate::items::ItemCatalogue {
    crate::items::ItemCatalogue::load(&data_dir()).expect("source items")
}

fn items() -> &'static crate::items::ItemCatalogue {
    static ITEMS: OnceLock<crate::items::ItemCatalogue> = OnceLock::new();
    ITEMS.get_or_init(load_items)
}

fn task_ir() -> crate::task_ir::TaskIrCatalogue {
    static TASK_IR: OnceLock<crate::task_ir::TaskIrCatalogue> = OnceLock::new();
    TASK_IR
        .get_or_init(|| crate::task_ir::TaskIrCatalogue::load(&data_dir()).expect("task IR"))
        .clone()
}

pub(super) fn world() -> SharedWorld {
    let mut skills = crate::skills::SkillCatalogue::default();
    skills.by_id.insert(BINDING_SKILL.into(), binding_skill());
    let mut world = World::new(
        HashMap::new(),
        skills,
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    world.data_mut().items = load_items();
    world.data_mut().task_ir = Some(task_ir());
    // A paused logical clock: effect and assistant ticks run only when a test
    // advances it, so every hook transition is deterministic.
    let clock = engine_clock::controlled_clock_at(1_000_000);
    clock.pause().expect("pause clock");
    world.set_simulation_clock(clock);
    world.data_mut().npc_templates.insert(
        HITTER.into(),
        Arc::new(NpcTemplate {
            name: HITTER.into(),
            source_class: 4,
            level: 99,
            life_max: 100,
            accuracy: 100_000,
            phys_atk: 100_000,
            ..Default::default()
        }),
    );
    world.data_mut().npc_templates.insert(
        CASTER.into(),
        Arc::new(NpcTemplate {
            name: CASTER.into(),
            source_class: 4,
            life_max: 100,
            magic_level: 1,
            ..Default::default()
        }),
    );
    world.spawn_map(
        MAP,
        &[
            (HITTER.into(), 1, POSITION.0 + 32, POSITION.1),
            (CASTER.into(), 1, POSITION.0 - 32, POSITION.1),
        ],
    );
    crate::world::share(world)
}

pub(super) fn player(name: &str) -> PlayerState {
    PlayerState {
        name: name.into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: MAP.into(),
            x: POSITION.0,
            y: POSITION.1,
            ..Default::default()
        },
        derived: xlqy3_shared::models::DerivedStats {
            speed: 4,
            life_max: 1_000,
            thew_max: 100,
            mana_max: 100,
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            level: 10,
            ..Default::default()
        },
        pools: xlqy3_shared::models::PlayerPools {
            life: 1_000,
            thew: 100,
            mana: 100,
            ..Default::default()
        },
        actor: xlqy3_shared::models::ActorState {
            entity_state: EntityState::Stand,
            ..Default::default()
        },
        ..Default::default()
    }
}

/// One desktop-local server process equivalent, served in-process.
pub(super) struct DesktopServer {
    pub(super) world: SharedWorld,
    directory: PathBuf,
    socket: PathBuf,
    pub(super) storage_url: String,
    shutdown: Option<tokio::sync::oneshot::Sender<()>>,
    task: Option<tokio::task::JoinHandle<Result<()>>>,
}

impl DesktopServer {
    pub(super) async fn start(world: SharedWorld) -> Result<Self> {
        // Short path: macOS limits Unix socket paths to 104 bytes.
        let directory = std::env::temp_dir().join(format!(
            "xlqy-lh-{}",
            &uuid::Uuid::new_v4().simple().to_string()[..12]
        ));
        std::fs::create_dir(&directory)?;
        std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o700))?;
        let socket = directory.join("ws.sock");
        let storage_url = format!("sqlite://{}", directory.join("save.sqlite3").display());
        crate::db::init_schema(&storage_url)?;
        let (shutdown, shutdown_rx) = tokio::sync::oneshot::channel();
        let task = {
            let (socket, world, storage_url) = (socket.clone(), world.clone(), storage_url.clone());
            tokio::spawn(async move {
                serve_unix_desktop(&socket, world, storage_url, false, async move {
                    let _ = shutdown_rx.await;
                })
                .await
            })
        };
        let deadline = tokio::time::Instant::now() + FRAME_TIMEOUT;
        while !socket.exists() {
            anyhow::ensure!(
                tokio::time::Instant::now() < deadline,
                "desktop socket never appeared"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        Ok(Self {
            world,
            directory,
            socket,
            storage_url,
            shutdown: Some(shutdown),
            task: Some(task),
        })
    }

    /// Persist `player` for a fresh local account and log it in over WS.
    async fn login(&self, account: &str, player: &PlayerState) -> Result<Ws> {
        self.login_as(account, player, Default::default()).await
    }

    /// Persist `player` and send its login with `locale`; returns the open
    /// socket right after `LoginOk`.
    pub(super) async fn connect_as(
        &self,
        account: &str,
        player: &PlayerState,
        locale: xlqy3_shared::i18n::RequestedLocale,
    ) -> Result<(Ws, S2cMsg)> {
        anyhow::ensure!(crate::db::verify_account(
            &self.storage_url,
            account,
            PASSWORD
        )?);
        crate::db::save_player(&self.storage_url, account, player)?;
        let stream = UnixStream::connect(&self.socket).await?;
        let (socket, response) =
            client_async(engine_ws::engine_request("ws://localhost/ws"), stream).await?;
        let mut ws = engine_ws::EngineWs::new(socket, &response);
        send(
            &mut ws,
            C2sMsg::Login {
                account: account.into(),
                password: PASSWORD.into(),
                version: xlqy3_shared::LOGIN_VERSION,
                client_kind: xlqy3_shared::models::ClientKind::Unspecified,
                locale,
            },
        )
        .await?;
        let reply = receive_until(&mut ws, |message| {
            matches!(message, S2cMsg::LoginOk { .. } | S2cMsg::LoginFail { .. })
        })
        .await?;
        Ok((ws, reply))
    }

    /// Log in with `locale` and select the character.
    pub(super) async fn login_as(
        &self,
        account: &str,
        player: &PlayerState,
        locale: xlqy3_shared::i18n::RequestedLocale,
    ) -> Result<Ws> {
        let (mut ws, reply) = self.connect_as(account, player, locale).await?;
        anyhow::ensure!(
            matches!(reply, S2cMsg::LoginOk { .. }),
            "login refused: {reply:?}"
        );
        send(
            &mut ws,
            C2sMsg::SelectChar {
                name: player.name.clone(),
            },
        )
        .await?;
        receive_until(&mut ws, |message| {
            matches!(message, S2cMsg::EnterMap { .. })
        })
        .await?;
        // The assistant snapshot is the last login baseline frame: the
        // session is now inside the game loop.
        receive_until(&mut ws, |message| {
            matches!(message, S2cMsg::AssistantSnapshot { .. })
        })
        .await?;
        Ok(ws)
    }

    pub(super) async fn wait_offline(&self, name: &str) -> Result<()> {
        let deadline = tokio::time::Instant::now() + FRAME_TIMEOUT;
        loop {
            if !self.world.lease().await.owners.linked.contains_key(name) {
                return Ok(());
            }
            anyhow::ensure!(
                tokio::time::Instant::now() < deadline,
                "{name} never left the game loop"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    async fn advance_clock(&self, delta: Duration) -> Result<()> {
        self.world.lease().await.simulation_clock.advance(delta)
    }

    pub(super) async fn stop(mut self) -> Result<()> {
        if let Some(shutdown) = self.shutdown.take() {
            let _ = shutdown.send(());
        }
        if let Some(task) = self.task.take() {
            tokio::time::timeout(FRAME_TIMEOUT, task)
                .await
                .context("desktop server shutdown timed out")???;
        }
        Ok(())
    }
}

impl Drop for DesktopServer {
    fn drop(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

pub(super) async fn send(ws: &mut Ws, message: C2sMsg) -> Result<()> {
    ws.send(Message::Binary(encode_c2s(&message).into()))
        .await?;
    Ok(())
}

/// The next server write as one buffer, as it was before large frames were
/// split: binary messages are joined until they end on a frame boundary
/// (the server sends a frame larger than `Limits::message_max_bytes` as several
/// messages; one message may still carry several small frames).
pub(super) async fn next_frame(ws: &mut Ws) -> Result<Vec<u8>> {
    let mut pending = Vec::new();
    loop {
        match ws.next().await.context("game WebSocket closed")?? {
            Message::Binary(bytes) => pending.extend_from_slice(&bytes),
            Message::Text(_) => bail!("game emitted a forbidden text frame"),
            Message::Close(_) => bail!("game WebSocket closed"),
            _ => continue,
        }
        let mut at = 0;
        while let Some(prefix) = pending.get(at..at + 4) {
            at += 4 + u32::from_le_bytes(prefix.try_into()?) as usize;
        }
        if at == pending.len() {
            return Ok(pending);
        }
    }
}

pub(super) async fn receive_until(
    ws: &mut Ws,
    mut wanted: impl FnMut(&S2cMsg) -> bool,
) -> Result<S2cMsg> {
    let mut observed = Vec::new();
    let result = tokio::time::timeout(FRAME_TIMEOUT, async {
        loop {
            let bytes = next_frame(ws).await?;
            if is_world_snapshot_frame(&bytes) {
                continue;
            }
            let Ok(message) = decode_s2c(&bytes) else {
                // Typed resource responses are not S2cMsg payloads.
                continue;
            };
            if wanted(&message) {
                return Ok(message);
            }
            if observed.len() == 16 {
                observed.remove(0);
            }
            observed.push(format!("{message:?}"));
        }
    })
    .await;
    match result {
        Ok(result) => result,
        Err(_) => Err(anyhow!("timed out; last frames {observed:#?}")),
    }
}

fn is_item_preparation(message: &S2cMsg, wanted: SkillPresentationKind) -> bool {
    matches!(
        message,
        S2cMsg::SkillPresentation { kind, cast_id, .. }
            if *kind == wanted && cast_id.starts_with(ITEM_PREPARATION_PREFIX)
    )
}

fn cast_id(message: &S2cMsg) -> String {
    let S2cMsg::SkillPresentation { cast_id, .. } = message else {
        panic!("expected a skill presentation: {message:?}");
    };
    cast_id.clone()
}

fn talisman_holder(name: &str) -> PlayerState {
    let mut player = player(name);
    player.inventory.bag[0] = Some(items().new_slot("土地符", 1).expect("土地符"));
    player
}

async fn start_item_preparation(ws: &mut Ws) -> Result<S2cMsg> {
    send(
        ws,
        C2sMsg::UseItem {
            container: ItemContainer::Bag,
            slot: 0,
        },
    )
    .await?;
    receive_until(ws, |message| {
        is_item_preparation(message, SkillPresentationKind::ActorEffect)
    })
    .await
}

#[tokio::test]
async fn ws_item_use_preparation_broadcasts_the_gather_qi_effect() {
    // Arrange
    let server = DesktopServer::start(world()).await.unwrap();
    let mut ws = server
        .login("lhprepare", &talisman_holder("聚气开始"))
        .await
        .unwrap();

    // Act
    let started = start_item_preparation(&mut ws).await.unwrap();

    // Assert
    let S2cMsg::SkillPresentation {
        skill_id,
        map_id,
        duration_ms,
        ..
    } = &started
    else {
        unreachable!()
    };
    assert!(skill_id.starts_with("效果/聚气/"), "{skill_id}");
    assert_eq!(map_id, MAP);
    assert_eq!(*duration_ms, 4_000);
    drop(ws);
    server.stop().await.unwrap();
}

#[tokio::test]
async fn ws_death_cancels_the_item_preparation_effect() {
    // Arrange
    let world = world();
    let server = DesktopServer::start(world.clone()).await.unwrap();
    let mut victim = talisman_holder("聚气死亡");
    victim.pools.life = 1;
    let mut ws = server.login("lhdeath", &victim).await.unwrap();
    let started = cast_id(&start_item_preparation(&mut ws).await.unwrap());
    let (npc_id, sender) = {
        let world = world.lease().await;
        (
            npc_id(&world, HITTER),
            world.mailboxes.npc_hits.address(&victim.name).unwrap(),
        )
    };
    let hit = NpcAggroHit {
        map_id: MAP.into(),
        npc_id,
        npc_name: HITTER.into(),
        target_player: victim.name.clone(),
        target_kind: NpcTargetKind::Player,
        target_entity_id: crate::world::player_entity_id(&victim.name),
        attack_kind: NpcAttackKind::Physical,
        ability: String::new(),
        target_origin_x: POSITION.0,
        target_origin_y: POSITION.1,
    };

    // Act: source hits may miss; a dead target ignores later hits.
    for _ in 0..32 {
        sender.send(hit.clone()).unwrap();
    }
    let cancelled = receive_until(&mut ws, |message| {
        is_item_preparation(message, SkillPresentationKind::Cancelled)
    })
    .await
    .unwrap();

    // Assert
    assert_eq!(cast_id(&cancelled), started);
    let online = world.lease().await.online[&victim.name].clone();
    assert!(online.actor.dead);
    assert!(online.pending.pending_item_use.is_none());
    drop(ws);
    server.stop().await.unwrap();
}

#[tokio::test]
async fn ws_disconnect_retires_the_item_preparation() {
    // Arrange
    let world = world();
    let server = DesktopServer::start(world.clone()).await.unwrap();
    let holder = talisman_holder("聚气断线");
    let mut ws = server.login("lhdisconnect", &holder).await.unwrap();
    let started = cast_id(&start_item_preparation(&mut ws).await.unwrap());
    let mut map_events = world.lease().await.maps[MAP].observe();

    // Act
    ws.close(None).await.unwrap();
    drop(ws);
    server.wait_offline(&holder.name).await.unwrap();

    // Assert: viewers on the map see the 聚气 effect cancelled.
    let mut cancelled = None;
    while let Ok(message) = map_events.try_recv() {
        if is_item_preparation(&message, SkillPresentationKind::Cancelled) {
            cancelled = Some(message);
        }
    }
    let cancelled = cancelled.expect("disconnect publishes the 聚气 cancellation");
    assert_eq!(cast_id(&cancelled), started);
    let saved = crate::db::load_player(&server.storage_url, "lhdisconnect", &holder.name)
        .unwrap()
        .unwrap();
    assert!(saved.pending.pending_item_use.is_none());
    server.stop().await.unwrap();
}

fn npc_id(world: &World, template: &str) -> String {
    world.maps[MAP]
        .npcs
        .iter()
        .find(|npc| npc.template.name == template)
        .unwrap_or_else(|| panic!("{template} spawned"))
        .id
        .clone()
}

/// Deliver one 缚身减速咒 magic hit through the owner's NPC-hit channel.
async fn bind(world: &SharedWorld, name: &str) {
    let world = world.lease().await;
    world
        .mailboxes
        .npc_hits
        .address(name)
        .unwrap()
        .send(NpcAggroHit {
            map_id: MAP.into(),
            npc_id: npc_id(&world, CASTER),
            npc_name: CASTER.into(),
            target_player: name.into(),
            target_kind: NpcTargetKind::Player,
            target_entity_id: crate::world::player_entity_id(name),
            attack_kind: NpcAttackKind::Magic,
            ability: BINDING_SKILL.into(),
            target_origin_x: POSITION.0,
            target_origin_y: POSITION.1,
        })
        .unwrap();
}

#[tokio::test]
async fn ws_state_update_carries_the_control_timers() {
    // Arrange
    let world = world();
    let server = DesktopServer::start(world.clone()).await.unwrap();
    let target = player("定身目标");
    let mut ws = server.login("lhcontrol", &target).await.unwrap();

    // Act
    bind(&world, &target.name).await;
    let state = receive_until(&mut ws, |message| {
        matches!(message, S2cMsg::StateUpdate { control, .. } if control.fixup_seconds > 0)
    })
    .await
    .unwrap();

    // Assert
    let S2cMsg::StateUpdate { control, .. } = state else {
        unreachable!()
    };
    assert_eq!(control.fixup_seconds, 3);
    assert_eq!(control.speed_seconds, 2);
    drop(ws);
    server.stop().await.unwrap();
}

#[tokio::test]
async fn ws_expired_slow_announces_the_restored_speed() {
    // Arrange: slowed from 4 to 2 for two source seconds.
    let world = world();
    let server = DesktopServer::start(world.clone()).await.unwrap();
    let target = player("减速到期");
    let mut ws = server.login("lhspeed", &target).await.unwrap();
    bind(&world, &target.name).await;
    receive_until(&mut ws, |message| {
        matches!(message, S2cMsg::StateUpdate { speed: 2, .. })
    })
    .await
    .unwrap();

    // Act
    for _ in 0..3 {
        server
            .advance_clock(Duration::from_millis(1_000))
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let restored = receive_until(&mut ws, |message| {
        matches!(message, S2cMsg::StateUpdate { speed: 4, .. })
    })
    .await;

    // Assert
    assert!(restored.is_ok(), "{restored:?}");
    drop(ws);
    server.stop().await.unwrap();
}

/// Waits for the server to close `ws`; fails if it stays open.
async fn wait_closed(ws: &mut Ws, within: Duration) -> Result<()> {
    tokio::time::timeout(within, async {
        loop {
            match ws.next().await {
                None | Some(Err(_)) | Some(Ok(Message::Close(_))) => return,
                Some(Ok(_)) => {}
            }
        }
    })
    .await
    .context("the server kept the WebSocket open")
}

#[tokio::test]
async fn ws_session_panic_closes_the_socket_and_frees_the_character() {
    // Arrange
    let world = world();
    let server = DesktopServer::start(world.clone()).await.unwrap();
    let hero = player("会话崩溃");
    let mut ws = server.login("lhpanic", &hero).await.unwrap();

    // Act
    super::session_guard::test_hooks::arm_panic(&hero.name);
    let closed = wait_closed(&mut ws, FRAME_TIMEOUT).await;

    // Assert
    closed.unwrap();
    server.wait_offline(&hero.name).await.unwrap();
    assert!(!world.lease().await.online.contains_key(&hero.name));
}

#[tokio::test]
async fn ws_idle_link_is_closed_and_the_character_saved() {
    // Arrange
    let world = world();
    let server = DesktopServer::start(world.clone()).await.unwrap();
    let hero = player("静默断开");
    super::session_guard::test_hooks::set_idle_timeout(&hero.name, Duration::from_secs(1));
    let mut ws = server.login("lhidle", &hero).await.unwrap();

    // Act
    let closed = wait_closed(&mut ws, FRAME_TIMEOUT).await;

    // Assert
    closed.unwrap();
    server.wait_offline(&hero.name).await.unwrap();
    let saved = crate::db::load_player(&server.storage_url, "lhidle", &hero.name).unwrap();
    assert!(saved.is_some());
    server.stop().await.unwrap();
}
