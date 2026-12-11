//! Real-session tests of `C2sAfkRequest`, 每日委托 and 离线挂机结算 against
//! the production catalogues and fixed spawns, and of the refusal of the
//! removed 任务挂机 actions.

use std::path::Path;

use xlqy3_shared::afk::{codec::decode_status_frame, AfkAction, AfkRequest, AfkResult};
use xlqy3_shared::encode::decode_s2c;
use xlqy3_shared::models::{AscClass, C2sMsg, PlayerState, S2cMsg};

use super::*;
use crate::world::{SessionVisibility, World};

fn production_world() -> World {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let templates = crate::world::load_npc_templates(&data).expect("NPC templates");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let passability = crate::passability::PassabilityMap::load(&data);
    let mounts = crate::mounts::MountCatalogue::load(&data).expect("mounts");
    let task_ir = crate::task_ir::TaskIrCatalogue::load(&data).expect("task IR");
    let task_objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load_with_ir(&data, &task_ir)
            .expect("task objectives");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let mut runtime = World::new(templates, skills, passability, mounts);
    runtime.data_mut().task_ir = Some(task_ir);
    runtime.data_mut().task_objectives = task_objectives;
    runtime.data_mut().source_portals =
        crate::teleport::SourcePortalCatalogue::load(&data).expect("source maps");
    runtime.source_drops = crate::loot::SourceDropCatalogue::load(&data).expect("drops");
    runtime.data_mut().items = items;
    crate::world::load_and_spawn_all_maps(&mut runtime, &data).expect("source NPCs");
    crate::afk::load(&mut runtime, &data).expect("afk declaration and jobs");
    runtime.simulation_clock = engine_clock::controlled_clock_at(1_800_000_000_000);
    runtime.simulation_clock.pause().expect("pause clock");
    runtime
}

fn frames(bytes: &[u8]) -> Vec<&[u8]> {
    let mut cursor = 0usize;
    let mut out = Vec::new();
    while cursor + 4 <= bytes.len() {
        let size = u32::from_le_bytes(bytes[cursor..cursor + 4].try_into().unwrap()) as usize;
        out.push(&bytes[cursor..cursor + 4 + size]);
        cursor += size + 4;
    }
    out
}

fn afk_status(bytes: &[u8]) -> Option<xlqy3_shared::afk::AfkStatus> {
    frames(bytes)
        .into_iter()
        .filter_map(decode_status_frame)
        .last()
}

fn npc_position(world: &World, map: &str, name: &str) -> (u16, u16) {
    world.maps[map]
        .npcs
        .iter()
        .find(|npc| npc.template.name == name)
        .map(|npc| (npc.x, npc.y))
        .unwrap_or_else(|| panic!("{name} on {map}"))
}

fn hero(map: &str, (x, y): (u16, u16)) -> PlayerState {
    PlayerState {
        name: "挂机请求测试".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: map.into(),
            x: x.saturating_sub(40),
            y: y,
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            level: 120,
            ..Default::default()
        },
        profile: xlqy3_shared::models::PlayerProfile {
            asc_class: AscClass::Fourth,
            ..Default::default()
        },
        wallet: xlqy3_shared::models::PlayerWallet {
            gold: 1_000_000,
            ..Default::default()
        },
        pools: xlqy3_shared::models::PlayerPools {
            life: 50_000,
            ..Default::default()
        },
        ..PlayerState::default()
    }
}

struct Session {
    world: SharedWorld,
    player: PlayerState,
    revision: i64,
    visibility: SessionVisibility,
    storage_url: String,
    account: String,
}

impl Session {
    async fn new(world: World, player: PlayerState) -> Self {
        let world = crate::world::share(world);
        let account = format!("afk-{}", uuid::Uuid::new_v4().simple());
        let storage_dir =
            std::env::temp_dir().join(format!("xlqy3-afk-quest-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&storage_dir).unwrap();
        let storage_url = format!("sqlite://{}", storage_dir.join("save.sqlite3").display());
        crate::db::init_schema(&storage_url).unwrap();
        crate::db::save_player(&storage_url, &account, &player).unwrap();
        crate::session::register_online_player(&world, &account, &player)
            .await
            .expect("register player");
        let visibility = SessionVisibility::new(
            &player.name,
            &player.location.map,
            player.location.x,
            player.location.y,
            &[],
        );
        Self {
            world,
            player,
            revision: 0,
            visibility,
            storage_url,
            account,
        }
    }

    async fn request(&mut self, action: AfkAction) -> Vec<u8> {
        let mut bytes = crate::session::Out::new();
        let offline_enabled = action == AfkAction::SetOffline;
        request(
            &mut self.player,
            &self.world,
            &mut bytes,
            AfkRequest {
                action,
                offline_enabled,
            },
        )
        .await
        .expect("afk request");
        crate::session::outgoing::wire_bytes(&bytes)
    }

    async fn send(&mut self, msg: C2sMsg) -> Vec<u8> {
        self.world
            .lease()
            .await
            .online
            .insert(self.player.name.clone(), self.player.clone());
        let mut bytes = crate::session::Out::new();
        crate::session::handle_authenticated_msg(
            msg,
            &self.account,
            &mut self.revision,
            &mut self.player,
            &self.world,
            &self.storage_url,
            &mut bytes,
            &mut None,
            &mut self.visibility,
        )
        .await
        .expect("authenticated message");
        crate::session::outgoing::wire_bytes(&bytes)
    }
}

#[tokio::test]
async fn status_request_answers_with_one_complete_afk_status() {
    // Arrange
    let world = production_world();
    let position = npc_position(&world, "江陵府", "钟步修");
    let mut session = Session::new(world, hero("江陵府", position)).await;

    // Act
    let bytes = session.request(AfkAction::SetOffline).await;

    // Assert
    let status = afk_status(&bytes).expect("S2cAfkStatus");
    assert_eq!(status.result, AfkResult::Ok);
    assert!(status.offline_enabled);
    assert_eq!(status.offline_percent, 70);
    assert_eq!(status.commissions.len(), 3, "today's commissions are drawn");
    assert!(session.player.afk.offline.enabled);
}

#[tokio::test]
async fn removed_quest_mode_actions_are_refused_with_a_typed_status() {
    for action in [
        AfkAction::SetQuestConfig,
        AfkAction::StartQuest,
        AfkAction::StopQuest,
    ] {
        // Arrange: an older client still offers 任务挂机.
        let world = production_world();
        let mut session = Session::new(world, hero("杭州城", (10_000, 10_000))).await;

        // Act
        let bytes = session.request(action).await;

        // Assert: one complete status, refused, nothing started.
        let status = afk_status(&bytes).expect("S2cAfkStatus");
        assert_eq!(status.result, AfkResult::Rejected, "{action:?}");
        assert_eq!(status.message, "任务挂机已移除，请使用仙侣助手挂机");
        assert!(
            !session.player.afk.offline.enabled,
            "a refused request changes nothing"
        );
        let world = session.world.lease().await;
        assert!(
            !world.assistant_runtimes.contains_key(&session.player.name)
                || world.assistant_runtimes[&session.player.name].phase
                    == crate::assistant::Phase::Idle
        );
    }
}

#[test]
fn a_removed_quest_mode_request_still_decodes_from_the_wire() {
    // Arrange: the deprecated `StartQuest` slot of `C2sAfkRequest`.
    let message = C2sMsg::AfkRequest {
        request: AfkRequest {
            action: AfkAction::StartQuest,
            offline_enabled: false,
        },
    };

    // Act
    let decoded = xlqy3_shared::encode::decode_c2s(&xlqy3_shared::encode::encode_c2s(&message));

    // Assert: the session gets it (and refuses it) instead of a decode error.
    assert!(matches!(
        decoded,
        Ok(C2sMsg::AfkRequest { request }) if request.action == AfkAction::StartQuest
    ));
}

#[tokio::test]
async fn login_settles_offline_time_with_a_report_and_ledger_grant() {
    // Arrange: logged out eight hours ago at 100 元神/h.
    let world = production_world();
    let now_ms = world.simulation_clock.unix_time_ms();
    let mut player = hero("杭州城", (10_000, 10_000));
    player.afk.offline.enabled = true;
    player.afk.offline.since_unix_ms = now_ms - 8 * 3_600_000;
    player.afk.offline.rate = Some(xlqy3_shared::afk::HourlyRate {
        numen: 100,
        gold: 1_000,
        items: Vec::new(),
        sample_days: 2,
    });
    let mut session = Session::new(world, player).await;
    let mut bytes = crate::session::Out::new();

    // Act
    settle_on_login(
        &session.account.clone(),
        &mut session.revision,
        &mut session.player,
        &session.world,
        &mut bytes,
    )
    .await
    .expect("settle");
    let bytes = crate::session::outgoing::wire_bytes(&bytes);

    // Assert
    let report = session
        .player
        .afk
        .offline
        .last_report
        .clone()
        .expect("report");
    assert!(report.settled_secs > 0 && report.settled_secs <= 8 * 3_600);
    assert_eq!(i64::from(session.player.progress.numen), report.numen);
    assert!(report.numen > 0);
    assert!(session
        .player
        .welfare
        .pending_grants
        .iter()
        .any(|grant| grant.source.starts_with(crate::afk::offline::LEDGER_KIND)));
    assert_eq!(session.player.afk.offline.since_unix_ms, 0);
    assert!(frames(&bytes).iter().any(|frame| matches!(
        decode_s2c(frame),
        Ok(S2cMsg::Chat { ref text, .. }) if text.starts_with("离线挂机报告")
    )));
    assert!(afk_status(&bytes).unwrap().last_report.is_some());
}

fn mount(world: &World, player: &mut PlayerState) {
    player.inventory.equip[8] = Some(world.data.items.new_slot("浮云", 1).expect("浮云"));
    player.mount_active = true;
    world.data.mounts.synchronize_player(player);
    assert!(player.is_mounted());
}

fn chat_texts(bytes: &[u8]) -> Vec<String> {
    frames(bytes)
        .into_iter()
        .filter_map(|frame| match decode_s2c(frame) {
            Ok(S2cMsg::Chat { text, .. }) => Some(text),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn portal_crossed_while_mounted_running_lands_standing_and_q_dismounts() {
    // Arrange: a rider mid-MountedRun inside the 杭州城 → 仙霞岭 trap.
    let world = production_world();
    let (portal_id, point) = world
        .data
        .source_portals
        .plain_region_portal("杭州城", "仙霞岭")
        .expect("a 杭州城 → 仙霞岭 trap region");
    let mut player = hero("杭州城", point);
    player.location.x = point.0;
    mount(&world, &mut player);
    player.actor.entity_state = xlqy3_shared::models::EntityState::MountedRun;
    player.motion.move_running = true;
    let mut session = Session::new(world, player).await;
    session.send(C2sMsg::UsePortal { portal_id }).await;
    assert_eq!(session.player.location.map, "仙霞岭");
    session.player.conn.last_mount_toggle = None;

    // Act: Q on the new map.
    let bytes = session.send(C2sMsg::SetMount { mounted: false }).await;

    // Assert: EnterMap's source DoStand left NPC_STAND, so Q dismounts.
    assert!(
        !chat_texts(&bytes)
            .iter()
            .any(|text| text == "只能在站立状态上下坐骑"),
        "{:?}",
        chat_texts(&bytes)
    );
    assert_eq!(
        session.player.actor.entity_state,
        xlqy3_shared::models::EntityState::Stand
    );
    assert!(!session.player.motion.move_running);
    assert!(!session.player.is_mounted());
}
