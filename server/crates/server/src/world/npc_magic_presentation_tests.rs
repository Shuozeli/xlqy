//! End-to-end monster magic: the selected 千年古藤 template (法术文件1 =
//! `\Skill\怪物\电疾之悟.txt`, 法术等级 1, faint 3) casts at an adjacent
//! player on the real one-second world timer. The map must carry the
//! `NM_NPC_MAGIC` action, the caster's `NPC_MAGIC` state, the visible spell
//! (`Released`, then exploding `Retired`), and the delayed hurt must reach
//! the target's session and apply the skill's damage and 眩晕.

use super::*;
use crate::world::{player_entity_id, tick_once, NpcAggroHit, World};
use std::{collections::HashMap, path::Path};
use tokio::sync::{broadcast, mpsc};
use xlqy3_shared::models::{
    ActionKind, ActionResultKind, EntityState, NpcTargetKind, PlayerState, S2cMsg,
};

const MAP: &str = "怪物法术测试地图";
const MONSTER: &str = "千年古藤";
const MAGIC_FILE: &str = "\\Skill\\怪物\\电疾之悟.txt";
const MAGIC_SKILL: &str = "怪物/电疾之悟";

fn data_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

fn target_player() -> PlayerState {
    PlayerState {
        name: "受法术者".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: MAP.into(),
            x: 1_056,
            y: 1_008,
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            level: 8,
            ..Default::default()
        },
        pools: xlqy3_shared::models::PlayerPools {
            life: 5_000,
            mana: 100,
            thew: 100,
            ..Default::default()
        },
        derived: xlqy3_shared::models::DerivedStats {
            life_max: 5_000,
            mana_max: 100,
            thew_max: 100,
            speed: 5,
            ..Default::default()
        },
        actor: xlqy3_shared::models::ActorState {
            entity_state: EntityState::Stand,
            ..Default::default()
        },
        ..Default::default()
    }
}

struct Scenario {
    world: crate::world::SharedWorld,
    npc_id: String,
    events: broadcast::Receiver<S2cMsg>,
    hits: mpsc::UnboundedReceiver<NpcAggroHit>,
}

async fn scenario(player: &PlayerState) -> Scenario {
    let data = data_dir();
    let template = crate::world::load_npc_templates(&data)
        .unwrap()
        .into_values()
        .find(|template| template.name == MONSTER)
        .expect("selected 千年古藤 template");
    assert_eq!(
        template.magic_files.first().map(String::as_str),
        Some(MAGIC_FILE)
    );
    let mut passability = crate::passability::PassabilityMap::new();
    passability.insert_test_map(MAP, 64, 64, vec![0; 64 * 64]);
    let mut world = World::new(
        HashMap::from([(MONSTER.to_string(), template)]),
        crate::skills::SkillCatalogue::load(&data),
        passability,
        crate::mounts::MountCatalogue::load(&data).unwrap(),
    );
    world.data_mut().items = crate::items::ItemCatalogue::load(&data).unwrap();
    let clock = engine_clock::controlled_clock_at(1_000_000);
    clock.pause().unwrap();
    world.set_simulation_clock(clock);
    world.spawn_map(MAP, &[(MONSTER.into(), 1, 1_000, 1_008)]);
    let map = world.maps.get_mut(MAP).unwrap();
    let npc = &mut map.npcs[0];
    npc.x = 1_000;
    npc.y = 1_008;
    npc.target_player = player.name.clone();
    npc.target_kind = NpcTargetKind::Player;
    npc.active_ai = true;
    npc.ai_timer = 0;
    let npc_id = npc.id.clone();
    let events = map.observe();
    let mut online = player.clone();
    let (epoch, now) = (world.movement_timer_epoch, world.simulation_clock.now());
    crate::movement::reset_runtime(&mut online, epoch, now);
    world.online.insert(player.name.clone(), online);
    let (hit_tx, hits) = mpsc::unbounded_channel();
    world.mailboxes.npc_hits.attach(player.name.clone(), hit_tx);
    Scenario {
        world: crate::world::share(world),
        npc_id,
        events,
        hits,
    }
}

fn drain(events: &mut broadcast::Receiver<S2cMsg>) -> Vec<S2cMsg> {
    std::iter::from_fn(|| events.try_recv().ok()).collect()
}

fn presentation_of(
    messages: &[S2cMsg],
    wanted: xlqy3_shared::models::SkillPresentationKind,
) -> Vec<&S2cMsg> {
    messages
        .iter()
        .filter(
            |message| matches!(message, S2cMsg::SkillPresentation { kind, .. } if *kind == wanted),
        )
        .collect()
}

#[test]
fn source_magic_files_map_to_catalogue_ids_case_insensitively() {
    // Arrange
    let files = [MAGIC_FILE, "\\skill\\新增\\下落\\002.txt", "怪物/缚身咒"];

    // Act
    let ids: Vec<String> = files.iter().map(|file| npc_magic_skill_id(file)).collect();

    // Assert
    assert_eq!(ids, vec![MAGIC_SKILL, "新增/下落/002", "怪物/缚身咒"]);
}

#[tokio::test]
async fn monster_magic_cast_is_broadcast_with_its_visible_spell() {
    // Arrange
    let player = target_player();
    let mut scenario = scenario(&player).await;

    // Act: the first active pass has m_Timer % 法术间隔 == 1.
    tick_once(&scenario.world).await;
    let cast = drain(&mut scenario.events);

    // Assert: NM_NPC_MAGIC action, NPC_MAGIC state and the released spell.
    let target_id = player_entity_id(&player.name);
    assert!(cast.iter().any(|message| matches!(
        message,
        S2cMsg::ActionResult {
            kind: ActionKind::Skill,
            result: ActionResultKind::Accepted,
            actor_id,
            target_id: action_target,
            ability,
            ..
        } if actor_id == &scenario.npc_id && action_target == &target_id && ability == MAGIC_FILE
    )));
    assert!(cast.iter().any(|message| matches!(
        message,
        S2cMsg::NpcChanged { npc } if npc.id == scenario.npc_id && npc.state == EntityState::Magic
    )));
    let released = presentation_of(&cast, xlqy3_shared::models::SkillPresentationKind::Released);
    assert!(
        !released.is_empty(),
        "monster cast has no visible spell: {cast:?}"
    );
    for message in released {
        let S2cMsg::SkillPresentation {
            actor_id,
            target_id: presentation_target,
            skill_id,
            map_id,
            level,
            ..
        } = message
        else {
            unreachable!();
        };
        assert_eq!(actor_id, &scenario.npc_id);
        assert_eq!(presentation_target, &target_id);
        assert_eq!(skill_id, MAGIC_SKILL);
        assert_eq!(map_id, MAP);
        assert_eq!(*level, 1);
    }
}

#[tokio::test]
async fn monster_magic_impact_explodes_and_faints_the_target() {
    // Arrange: the cast pass has run and queued its delayed source hurt.
    let mut player = target_player();
    let mut scenario = scenario(&player).await;
    tick_once(&scenario.world).await;
    let released = drain(&mut scenario.events);
    let cast_id = released
        .iter()
        .find_map(|message| match message {
            S2cMsg::SkillPresentation { cast_id, .. } => Some(cast_id.clone()),
            _ => None,
        })
        .expect("released monster spell");

    // Act: the next timer pass is the AddSpcHurt delay-1 boundary.
    tick_once(&scenario.world).await;
    let impact = drain(&mut scenario.events);
    let hit = scenario
        .hits
        .try_recv()
        .expect("delayed hurt reaches the target session");
    let mut revision = 0;
    let messages = crate::session::advance_npc_hit(
        "monster-magic-test",
        &mut revision,
        &mut player,
        &scenario.world,
        "",
        hit,
    )
    .await
    .unwrap();

    // Assert: the spell explodes at the target and its skill resolves.
    let retired = presentation_of(
        &impact,
        xlqy3_shared::models::SkillPresentationKind::Retired,
    );
    assert!(
        !retired.is_empty(),
        "monster spell never retires: {impact:?}"
    );
    assert!(retired.iter().all(|message| matches!(
        message,
        S2cMsg::SkillPresentation { cast_id: retired_id, skill_id, explode: true, .. }
            if retired_id == &cast_id && skill_id == MAGIC_SKILL
    )));
    assert_eq!(player.effects.timers[crate::effects::TIMER_FAINT], 3);
    assert!(messages.iter().any(|message| matches!(
        message,
        S2cMsg::ActionResult {
            kind: ActionKind::Skill,
            result: ActionResultKind::Hit | ActionResultKind::Miss,
            actor_id,
            ..
        } if actor_id == &scenario.npc_id
    )));
}

#[test]
fn zero_attack_interval_template_attacks_on_the_source_two_second_cadence() {
    // Arrange: 妖狐 (仙霞岭/016) has no 攻击时间 in the export; the source
    // loader reads it as 2 (GameMain.cpp:12388, minimum 12407-12408).
    let template = crate::world::load_npc_templates(&data_dir())
        .unwrap()
        .remove("npc-template/fixed/华东/仙霞岭/016")
        .expect("selected 妖狐 template");
    let mut passability = crate::passability::PassabilityMap::new();
    passability.insert_test_map(MAP, 64, 64, vec![0; 64 * 64]);
    let player = target_player();
    let players = HashMap::from([(
        player.name.clone(),
        crate::world::NpcPlayerSnapshot {
            name: player.name.clone(),
            map: MAP.into(),
            x: player.location.x,
            y: player.location.y,
            direction: 0,
            basic_attack_target: String::new(),
            life: player.pools.life,
            life_max: player.derived.life_max,
            dead: false,
            hidden: false,
        },
    )]);
    let mut world = World::new(
        HashMap::from([(template.name.clone(), template.clone())]),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::load(&data_dir()).unwrap(),
    );
    world.spawn_map(MAP, &[(template.name.clone(), 1, 1_000, 1_008)]);
    let mut map = world.maps.remove(MAP).unwrap();
    let npc = &mut map.npcs[0];
    npc.x = 1_000;
    npc.y = 1_008;
    npc.target_player = player.name.clone();
    npc.target_kind = NpcTargetKind::Player;
    npc.active_ai = true;
    npc.ai_timer = 0;
    // The export (like GameMain.cpp:12373 生命 default 0) gives it no life;
    // a script-raised life isolates the interval under test.
    npc.hp = 100;
    let mut rng = rand::rngs::mock::StepRng::new(0, 0);

    // Act: three one-second ProcessActNpcAI passes.
    let passes: Vec<usize> = (0..3)
        .map(|_| {
            map.process_active_npcs(&players, &passability, &mut rng)
                .len()
        })
        .collect();

    // Assert: m_Timer % 2 == 1 attacks on passes 1 and 3.
    assert_eq!(template.attack_interval_secs, 2);
    assert_eq!(passes, vec![1, 0, 1]);
}
