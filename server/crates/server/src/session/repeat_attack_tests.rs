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
        effects: Default::default(),
        target_player: String::new(),
        target_kind: NpcTargetKind::Player,
        owned_target_id: String::new(),
        active_ai: false,
        contributions: Vec::new(),
        pet_species: String::new(),
        transmog_skin: String::new(),
    }
}

fn hero() -> PlayerState {
    PlayerState {
        name: "连击者".into(),
        map: MAP.into(),
        x: 1_000,
        y: 1_000,
        level: 20,
        life: 500,
        life_max: 500,
        entity_state: EntityState::Stand,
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
    assert_eq!(player.basic_attack_target, "entity/npc/ant");
    assert_eq!(player.basic_attack_phase, BASIC_ATTACK_RECOVERING);
    assert_eq!(
        player.basic_attack_deadline,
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
    assert_eq!(player.basic_attack_phase, BASIC_ATTACK_WINDING_UP);
}

/// A repeated swing whose route a worker is still planning.
async fn waiting_swing(
    monster_at: (u16, u16),
) -> (
    SharedWorld,
    PlayerState,
    tokio::sync::mpsc::Receiver<crate::world::LaterStep>,
) {
    let world = shared_world(vec![monster("entity/npc/ant", monster_at.0, monster_at.1)]);
    let mut player = hero();
    let later = {
        let mut world = world.lease().await;
        world.online.insert(player.name.clone(), player.clone());
        world.hold_workers();
        world.mailboxes.later.open_owned(&player.name)
    };
    let mut writer = crate::session::Out::new();
    let begun = begin_basic_attack_cycle(
        "entity/npc/ant",
        true,
        Instant::now(),
        &mut player,
        &world,
        &mut writer,
    )
    .await
    .unwrap();
    assert!(!begun && basic_results(&decode_frames(&writer)).is_empty());
    (world, player, later)
}

async fn take_step(
    world: &SharedWorld,
    player: &mut PlayerState,
    later: &mut tokio::sync::mpsc::Receiver<crate::world::LaterStep>,
) -> Vec<S2cMsg> {
    let step = later.try_recv().expect("the worker has answered");
    let mut visibility = SessionVisibility::new(&player.name, &player.map, 1_000, 1_000, &[]);
    later_step::take(
        step,
        "swing",
        &mut 0,
        player,
        world,
        "invalid://no-storage",
        &mut Out::new(),
        &mut None,
        &mut visibility,
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn a_repeat_goes_on_or_stops_once_its_route_is_known() {
    for (monster_at, expected) in [
        ((1_063, 1_040), ActionResultKind::Accepted),
        ((1_096, 1_000), ActionResultKind::Rejected),
    ] {
        // Arrange
        let (world, mut player, mut later) = waiting_swing(monster_at).await;

        // Act
        world.lease().await.finish_held_jobs(None);
        let results = basic_results_of(&take_step(&world, &mut player, &mut later).await);

        // Assert
        assert_eq!(results, [expected], "{monster_at:?}");
    }
}

#[tokio::test]
async fn a_repeat_without_an_answer_swings_from_where_it_stands() {
    // Arrange
    let (world, mut player, mut later) = waiting_swing((1_096, 1_000)).await;

    // Act
    let refused = crate::workers::NotReady::Refused;
    world.lease().await.finish_held_jobs(Some(refused));
    let results = basic_results_of(&take_step(&world, &mut player, &mut later).await);

    // Assert
    assert_eq!(results, [ActionResultKind::Accepted]);
}

#[tokio::test]
async fn a_repeat_is_forgotten_when_the_player_has_walked_off() {
    // Arrange
    let (world, mut player, mut later) = waiting_swing((1_063, 1_040)).await;
    player.move_running = true;
    world_job::publish(&world, &player).await;

    // Act
    world.lease().await.finish_held_jobs(None);
    let results = basic_results_of(&take_step(&world, &mut player, &mut later).await);

    // Assert
    assert!(results.is_empty());
    assert_eq!(player.basic_attack_phase, BASIC_ATTACK_IDLE);
}

#[tokio::test]
async fn a_repeat_is_forgotten_when_the_attack_was_called_off() {
    // Arrange: standing still again, but no longer attacking.
    let (world, mut player, mut later) = waiting_swing((1_063, 1_040)).await;
    clear_basic_attack(&mut player);
    world_job::publish(&world, &player).await;

    // Act
    world.lease().await.finish_held_jobs(None);
    let results = basic_results_of(&take_step(&world, &mut player, &mut later).await);

    // Assert
    assert!(results.is_empty());
    assert_eq!(player.basic_attack_phase, BASIC_ATTACK_IDLE);
}

fn basic_results_of(messages: &[S2cMsg]) -> Vec<ActionResultKind> {
    basic_results(messages)
        .into_iter()
        .map(|result| result.0)
        .collect()
}
