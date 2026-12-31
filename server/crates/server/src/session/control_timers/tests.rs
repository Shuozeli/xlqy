//! 定身/眩晕 reach the owner's client through `S2cStateUpdate`; the server's
//! RecvSpcRun keeps its source behaviour of not consulting either timer.

use super::*;
use crate::effects::{tick_player_effects, TIMER_FAINT, TIMER_FIXUP};
use crate::session::{handle_msg, state_update};
use crate::skills::{SkillCatalogue, SkillLevel, SkillTemplate};
use crate::world::{NpcAggroHit, NpcAttackKind, SessionVisibility, SharedWorld, World};
use std::{collections::HashMap, sync::Arc};
use xlqy3_shared::models::*;

const MAP: &str = "定身测试地图";
const ROOT_SKILL: &str = "怪物/缚身咒";

fn root_skill() -> SkillTemplate {
    SkillTemplate {
        id: ROOT_SKILL.into(),
        name: "缚身咒".into(),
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
        runtime_base: SkillLevel::default(),
        levels: vec![SkillLevel {
            effects: [("fixup".to_string(), 3)].into_iter().collect(),
            ..Default::default()
        }],
        anim_timing: Default::default(),
        semantic: Default::default(),
    }
}

fn player() -> PlayerState {
    PlayerState {
        name: "被定身者".into(),
        map: MAP.into(),
        x: 320,
        y: 320,
        speed: 5,
        life: 1_000,
        life_max: 1_000,
        thew: 100,
        thew_max: 100,
        mana: 100,
        mana_max: 100,
        entity_state: EntityState::Stand,
        ..Default::default()
    }
}

async fn world_with_caster(player: &PlayerState) -> SharedWorld {
    let mut skills = SkillCatalogue::default();
    let root = root_skill();
    skills.by_id.insert(root.id.clone(), root);
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let mut world = World::new(
        HashMap::new(),
        skills,
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::load(&data).unwrap(),
    );
    world.data_mut().items = crate::items::ItemCatalogue::load(&data).unwrap();
    let clock = engine_clock::controlled_clock_at(1_000_000);
    clock.pause().unwrap();
    world.set_simulation_clock(clock);
    world.data_mut().npc_templates.insert(
        "施法怪".into(),
        Arc::new(NpcTemplate {
            name: "施法怪".into(),
            source_class: 4,
            life_max: 100,
            magic_level: 1,
            ..Default::default()
        }),
    );
    world.spawn_map(MAP, &[("施法怪".into(), 1, 400, 320)]);
    let mut online = player.clone();
    let (epoch, now) = (world.movement_timer_epoch, world.simulation_clock.now());
    crate::movement::reset_runtime(&mut online, epoch, now);
    world.online.insert(player.name.clone(), online);
    crate::world::share(world)
}

async fn npc_hit(
    player: &mut PlayerState,
    world: &SharedWorld,
    attack_kind: NpcAttackKind,
) -> Vec<S2cMsg> {
    let npc_id = world.lease().await.maps[MAP].npcs[0].id.clone();
    let hit = NpcAggroHit {
        map_id: MAP.into(),
        npc_id,
        npc_name: "施法怪".into(),
        target_player: player.name.clone(),
        target_kind: NpcTargetKind::Player,
        target_entity_id: crate::world::player_entity_id(&player.name),
        attack_kind,
        ability: ROOT_SKILL.into(),
        target_origin_x: player.x,
        target_origin_y: player.y,
    };
    let mut revision = 0;
    crate::session::advance_npc_hit("root-test", &mut revision, player, world, "", hit)
        .await
        .unwrap()
}

fn control_of(messages: &[S2cMsg]) -> Option<ControlTimers> {
    messages.iter().rev().find_map(|message| match message {
        S2cMsg::StateUpdate { control, .. } => Some(*control),
        _ => None,
    })
}

async fn projected_control(player: &PlayerState, world: &SharedWorld) -> ControlTimers {
    control_of(&[state_update(player, world).await]).unwrap()
}

#[tokio::test]
async fn monster_root_magic_hit_sends_the_remaining_fixup_seconds() {
    // Arrange
    let mut player = player();
    let world = world_with_caster(&player).await;

    // Act
    let messages = npc_hit(&mut player, &world, NpcAttackKind::Magic).await;

    // Assert
    assert_eq!(player.effects.timers[TIMER_FIXUP], 3);
    assert_eq!(
        control_of(&messages),
        Some(ControlTimers {
            fixup_seconds: 3,
            ..ControlTimers::default()
        })
    );
}

#[tokio::test]
async fn run_is_still_accepted_while_rooted_like_recv_spc_run() {
    // Arrange: RecvSpcRun only checks death, m_OnSale and the speed.
    let mut player = player();
    player.effects.timers[TIMER_FIXUP] = 3;
    let world = world_with_caster(&player).await;
    let mut visibility = SessionVisibility::new(&player.name, MAP, player.x, player.y, &[]);
    let run = C2sMsg::Run {
        x: player.x,
        y: player.y,
        dest_x: 480,
        dest_y: 320,
        speed: crate::movement::authoritative_speed(&player),
    };

    // Act
    let mut bytes = crate::session::Out::new();
    handle_msg(
        run,
        &mut player,
        &world,
        "invalid://no-storage",
        &mut bytes,
        &mut None,
        &mut visibility,
    )
    .await
    .unwrap();

    // Assert
    assert!(player.move_running);
    assert_eq!(player.effects.timers[TIMER_FIXUP], 3);
}

#[tokio::test]
async fn expired_root_projects_zero_seconds() {
    // Arrange
    let mut player = player();
    let world = world_with_caster(&player).await;
    npc_hit(&mut player, &world, NpcAttackKind::Magic).await;
    let skills = world.lease().await.data.skills.clone();

    // Act: three source SpcOnTimer seconds.
    tick_player_effects(&mut player, &skills, 3);

    // Assert
    assert_eq!(projected_control(&player, &world).await, ControlTimers::default());
}

#[tokio::test]
async fn physical_hit_releases_faint_and_tells_the_client() {
    // Arrange
    let mut player = player();
    player.effects.timers[TIMER_FAINT] = 4;
    let world = world_with_caster(&player).await;

    // Act
    let messages = npc_hit(&mut player, &world, NpcAttackKind::Physical).await;

    // Assert
    assert_eq!(player.effects.timers[TIMER_FAINT], 0);
    assert_eq!(control_of(&messages).map(|c| c.faint_seconds), Some(0));
}

#[test]
fn death_clears_every_control_countdown() {
    // Arrange
    let mut player = player();
    player.effects.timers[TIMER_FIXUP] = 3;
    player.effects.timers[TIMER_FAINT] = 2;
    player.effects.timers[crate::effects::TIMER_SPEED_TIME] = 5;

    // Act
    crate::effects::clear_player_effects_on_death(&mut player);

    // Assert
    assert_eq!(project(&player), ControlTimers::default());
}

#[test]
fn negative_source_slots_are_clamped_like_recv_spc_state_effect() {
    // Arrange
    let mut player = player();
    player.effects.timers[TIMER_FIXUP] = -2;

    // Act
    let control = project(&player);

    // Assert
    assert_eq!(control.fixup_seconds, 0);
}

#[test]
fn the_client_is_told_whether_it_is_slowed_or_sped_up() {
    // Arrange
    let mut player = player();
    player.speed = 4;
    player.effects.timers[crate::effects::TIMER_SPEED_TIME] = 3;
    let mut says = Vec::new();

    // Act
    for speed in [2, 8] {
        player.effects.timers[crate::effects::TIMER_SPEED] = speed;
        says.push(project(&player).speed_change);
    }
    player.effects.timers[crate::effects::TIMER_SPEED_TIME] = 0;
    says.push(project(&player).speed_change);

    // Assert
    assert_eq!(says, [-1, 1, 0]);
}

#[test]
fn immunity_projects_as_the_sixth_state_effect_slot() {
    // Arrange: NM_SPC_STATEEFFECT Effect[6] is m_StateEffect[EFFECT_IMMUNITY].
    let mut player = player();
    player.effects.timers[crate::effects::TIMER_IMMUNITY] = 4;

    // Act
    let control = project(&player);

    // Assert
    assert_eq!(
        control,
        ControlTimers {
            immunity_seconds: 4,
            ..ControlTimers::default()
        }
    );
}

#[test]
fn stealth_and_anti_stealth_timers_project_into_control_and_player_view() {
    // Arrange
    let mut player = player();
    let skills = crate::skills::SkillCatalogue::default();
    assert!(!crate::world::player_view_with(&player, &skills, None).hidden);

    // Act: activate EFFECT_HIDE and EFFECT_FIND_HIDE.
    player.effects.timers[crate::effects::TIMER_HIDE] = 15;
    player.effects.timers[crate::effects::TIMER_FIND_HIDE] = 8;
    let control = project(&player);
    let view = crate::world::player_view_with(&player, &skills, None);

    // Assert
    assert_eq!(control.hide_seconds, 15);
    assert_eq!(control.find_hide_seconds, 8);
    assert!(view.hidden);

    // Clearing timers returns to visible, unless GM HIDE flag is active.
    player.effects.timers[crate::effects::TIMER_HIDE] = 0;
    assert!(!crate::world::player_view_with(&player, &skills, None).hidden);
    player.source_flags[crate::source_flags::HIDE] = 30;
    assert!(crate::world::player_view_with(&player, &skills, None).hidden);
    assert_eq!(project(&player).hide_seconds, 1);
}
