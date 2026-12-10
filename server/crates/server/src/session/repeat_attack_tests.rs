//! The basic-attack auto-repeat follows the source player AI: it swings again
//! inside the strict 64x32 box, or when `DoRun(target)` finds no path and
//! falls through to `DoWithObject` (blade2/src/KmNpc.cpp:255-262, 1074-1086).

use super::*;
use crate::world::{MapInstance, World};
use std::sync::Arc;
use xlqy3_shared::models::{EntityInteraction, NpcInstance, NpcTargetKind, NpcTemplate};

const MAP: &str = "连击会话图";

fn data() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

fn decode_frames(bytes: &crate::session::Out) -> Vec<S2cMsg> {
    crate::session::outgoing::game_messages(bytes)
}

fn shared_world(npcs: Vec<NpcInstance>) -> SharedWorld {
    let mut passability = crate::passability::PassabilityMap::new();
    passability.insert_test_map(MAP, 64, 64, vec![0; 64 * 64]);
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        passability,
        crate::mounts::MountCatalogue::load(&data()).expect("mounts"),
    );
    let mut map = MapInstance::new(MAP.into());
    map.npcs = npcs;
    world.maps.insert(MAP.into(), map);
    crate::world::share(world)
}

fn monster(id: &str, x: u16, y: u16) -> NpcInstance {
    NpcInstance {
        id: id.to_string(),
        spawn_id: format!("spawn/{id}"),
        owner_name: String::new(),
        entity_kind: EntityKind::Enemy,
        chr_file: "/char/test.chr".into(),
        direction: 0,
        state: EntityState::Stand,
        interaction: EntityInteraction::PassiveAttack,
        source_action: 1,
        anchor_x: x,
        anchor_y: y,
        has_anchor: true,
        home_x: x,
        home_y: y,
        provenance: Default::default(),
        template: Arc::new(NpcTemplate {
            name: "测试怪".into(),
            level: 10,
            life_max: 100,
            ..NpcTemplate::default()
        }),
        element: xlqy3_shared::wu_xing::WuXing::None,
        hp: 100,
        x,
        y,
        relive_timer: 0,
        temporary_lifetime_secs: 0,
        ai_timer: 0,
        death_effect_cleanup_pending: false,
        kill_settlement_pending: false,
        effects: Default::default(),
        target_player: String::new(),
        target_kind: NpcTargetKind::Player,
        owned_target_id: String::new(),
        active_ai: false,
        contributions: Vec::new(),
    }
}

fn hero() -> PlayerState {
    PlayerState {
        name: "连击者".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: MAP.into(),
            x: 1_000,
            y: 1_000,
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            level: 20,
            ..Default::default()
        },
        pools: xlqy3_shared::models::PlayerPools {
            life: 500,
            ..Default::default()
        },
        derived: xlqy3_shared::models::DerivedStats {
            life_max: 500,
            ..Default::default()
        },
        actor: xlqy3_shared::models::ActorState {
            entity_state: EntityState::Stand,
            ..Default::default()
        },
        ..PlayerState::default()
    }
}

#[allow(dead_code)]
fn basic_results(frames: &[S2cMsg]) -> Vec<(ActionResultKind, String, String, u8)> {
    frames
        .iter()
        .filter_map(|frame| match frame {
            S2cMsg::ActionResult {
                kind: ActionKind::BasicAttack,
                result,
                target_id,
                ability,
                direction,
                ..
            } => Some((*result, target_id.clone(), ability.clone(), *direction)),
            _ => None,
        })
        .collect()
}

async fn repeat_against(monster_at: (u16, u16)) -> Vec<(ActionResultKind, String, String, u8)> {
    let world = shared_world(vec![monster("entity/npc/ant", monster_at.0, monster_at.1)]);
    let mut player = hero();
    let mut writer = crate::session::Out::new();
    begin_basic_attack_cycle(
        "entity/npc/ant",
        true,
        Instant::now(),
        &mut player,
        &world,
        &mut writer,
    )
    .await
    .unwrap();
    basic_results(&decode_frames(&writer))
}

#[tokio::test]
async fn repeat_continues_when_the_occupied_diagonal_cell_refuses_the_route() {
    // Arrange: dx 63, dy 40 puts the standing monster in the diagonal
    // neighbour cell; FindPath refuses the occupied one-step route.
    let monster_at = (1_063, 1_040);

    // Act
    let results = repeat_against(monster_at).await;

    // Assert
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].0, ActionResultKind::Accepted);
}

#[tokio::test]
async fn repeat_stops_when_a_route_can_still_approach_the_target() {
    // Arrange: two open cells away; the source AI would run, not swing.
    let monster_at = (1_096, 1_000);

    // Act
    let results = repeat_against(monster_at).await;

    // Assert
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].0, ActionResultKind::Rejected);
}

#[tokio::test]
async fn a_stunned_repeat_keeps_its_target_instead_of_being_refused() {
    // Arrange: the monster's spell has just stunned the attacker.
    let world = shared_world(vec![monster("entity/npc/ant", 1_032, 1_000)]);
    let mut player = hero();
    player.effects.timers[crate::effects::TIMER_FAINT] = 3;
    let now = Instant::now();
    let mut writer = crate::session::Out::new();

    // Act
    begin_basic_attack_cycle(
        "entity/npc/ant",
        true,
        now,
        &mut player,
        &world,
        &mut writer,
    )
    .await
    .unwrap();

    // Assert
    assert!(basic_results(&decode_frames(&writer)).is_empty());
    assert_eq!(player.attack.basic_attack_target, "entity/npc/ant");
    assert_eq!(player.attack.basic_attack_phase, BASIC_ATTACK_RECOVERING);
    assert_eq!(
        player.attack.basic_attack_deadline,
        Some(now + STUNNED_ATTACK_RETRY)
    );
}

#[tokio::test]
async fn an_attack_held_through_a_stun_swings_once_the_stun_is_over() {
    // Arrange: held through a stun that has now worn off.
    let world = shared_world(vec![monster("entity/npc/ant", 1_032, 1_000)]);
    let mut player = hero();
    let now = Instant::now();
    hold_basic_attack_through_stun("entity/npc/ant", now, &mut player);
    let mut writer = crate::session::Out::new();

    // Act
    advance_basic_attack_inner(now + STUNNED_ATTACK_RETRY, &mut player, &world, &mut writer)
        .await
        .unwrap();

    // Assert
    let results = basic_results(&decode_frames(&writer));
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].0, ActionResultKind::Accepted);
    assert_eq!(player.attack.basic_attack_phase, BASIC_ATTACK_WINDING_UP);
}
