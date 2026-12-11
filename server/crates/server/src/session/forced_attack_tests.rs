//! Ctrl+left-click forced attack (WORLD-03): the swing cycle the server runs
//! for `C2sMsg::ForcedAttack` (GameClient GameMain.cpp:736-744,
//! blade2/src/KmNpc.cpp:319-370), and the 眩晕/免疫 gate `KmNpc::DoAttack`
//! applies to it and to targeted basic attacks alike.

use super::*;
use crate::world::{MapInstance, World};
use std::sync::Arc;
use xlqy3_shared::models::{EntityInteraction, NpcInstance, NpcTargetKind, NpcTemplate};

const MAP: &str = "强制攻击会话图";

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
        name: "强攻者".into(),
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

#[tokio::test]
async fn forced_attack_at_empty_ground_swings_toward_the_clicked_cell() {
    // Arrange
    let world = shared_world(Vec::new());
    let mut player = hero();
    let mut writer = crate::session::Out::new();

    // Act
    let started = begin_forced_attack(
        1_096,
        1_000,
        Instant::now(),
        &mut player,
        &world,
        &mut writer,
    )
    .await
    .unwrap();

    // Assert
    let results = basic_results(&decode_frames(&writer));
    let east = movement::source_direction_from_vector(96, 0);
    assert!(started);
    assert_eq!(results.len(), 1);
    let (result, target_id, ability, direction) = &results[0];
    assert_eq!(*result, ActionResultKind::Accepted);
    assert!(target_id.is_empty());
    assert!(matches!(ability.as_str(), "攻01" | "攻02"));
    assert_eq!(*direction, east);
    assert!(player.attack.basic_attack_forced);
}

#[tokio::test]
async fn forced_swing_at_nothing_ends_without_a_rejection_or_a_repeat() {
    // Arrange
    let world = shared_world(Vec::new());
    let mut player = hero();
    let start = Instant::now();
    let mut setup = crate::session::Out::new();
    begin_forced_attack(1_096, 1_000, start, &mut player, &world, &mut setup)
        .await
        .unwrap();
    let mut writer = crate::session::Out::new();

    // Act
    let after_hit = start + BASIC_ATTACK_WIND_UP;
    advance_basic_attack_inner(after_hit, &mut player, &world, &mut writer)
        .await
        .unwrap();
    let after_recovery = start + BASIC_ATTACK_ANIMATION + BASIC_ATTACK_RECOVERY;
    advance_basic_attack_inner(after_recovery, &mut player, &world, &mut writer)
        .await
        .unwrap();

    // Assert
    assert!(basic_results(&decode_frames(&writer)).is_empty());
    assert_eq!(player.attack.basic_attack_phase, BASIC_ATTACK_IDLE);
    assert!(!player.attack.basic_attack_forced);
}

#[tokio::test]
async fn forced_attack_takes_the_monster_standing_in_front() {
    // Arrange
    let world = shared_world(vec![monster("前方怪", 1_100, 1_000)]);
    let mut player = hero();
    let mut writer = crate::session::Out::new();

    // Act
    begin_forced_attack(
        1_096,
        1_000,
        Instant::now(),
        &mut player,
        &world,
        &mut writer,
    )
    .await
    .unwrap();

    // Assert
    let results = basic_results(&decode_frames(&writer));
    assert_eq!(results[0].0, ActionResultKind::Accepted);
    assert_eq!(results[0].1, "前方怪");
    assert_eq!(player.attack.basic_attack_target, "前方怪");
}

#[tokio::test]
async fn transformed_forced_attack_uses_the_plain_attack_clip() {
    // Arrange
    let world = shared_world(Vec::new());
    let mut player = hero();
    player.profile.cloth_appearance = 256;
    let mut writer = crate::session::Out::new();

    // Act
    begin_forced_attack(
        1_096,
        1_000,
        Instant::now(),
        &mut player,
        &world,
        &mut writer,
    )
    .await
    .unwrap();

    // Assert
    let results = basic_results(&decode_frames(&writer));
    assert_eq!(results[0].2, "攻击");
    assert_eq!(player.attack.basic_attack_action, SOURCE_NPC_ATTACK_ACTION);
}

#[tokio::test]
async fn a_stunned_player_cannot_force_attack() {
    // Arrange
    let world = shared_world(Vec::new());
    let mut player = hero();
    player.effects.timers[crate::effects::TIMER_FAINT] = 3;
    let mut writer = crate::session::Out::new();

    // Act
    let started = begin_forced_attack(
        1_096,
        1_000,
        Instant::now(),
        &mut player,
        &world,
        &mut writer,
    )
    .await
    .unwrap();

    // Assert
    let results = basic_results(&decode_frames(&writer));
    assert!(!started);
    assert_eq!(results[0].0, ActionResultKind::Rejected);
}

async fn targeted_attack_with_timer(
    timer: Option<usize>,
) -> (bool, Vec<ActionResultKind>, PlayerState) {
    let world = shared_world(vec![monster("近身怪", 1_032, 1_000)]);
    let mut player = hero();
    if let Some(timer) = timer {
        player.effects.timers[timer] = 3;
    }
    let mut writer = crate::session::Out::new();
    let started = begin_basic_attack_cycle(
        "近身怪",
        false,
        Instant::now(),
        &mut player,
        &world,
        &mut writer,
    )
    .await
    .unwrap();
    let results = basic_results(&decode_frames(&writer))
        .into_iter()
        .map(|(result, ..)| result)
        .collect();
    (started, results, player)
}

// `KmNpc::DoAttack` returns without a swing, but the clicked target stays the
// AI's `m_Object`: the swing comes when the stun ends, with no refusal.
#[tokio::test]
async fn an_immune_player_holds_a_targeted_basic_attack_without_swinging() {
    // Arrange
    let immunity = Some(crate::effects::TIMER_IMMUNITY);

    // Act
    let (started, results, player) = targeted_attack_with_timer(immunity).await;

    // Assert
    assert!(!started);
    assert!(results.is_empty());
    assert_eq!(player.attack.basic_attack_target, "近身怪");
}

#[tokio::test]
async fn a_stunned_player_holds_a_targeted_basic_attack_without_swinging() {
    // Arrange
    let faint = Some(crate::effects::TIMER_FAINT);

    // Act
    let (started, results, player) = targeted_attack_with_timer(faint).await;

    // Assert
    assert!(!started);
    assert!(results.is_empty());
    assert_eq!(player.attack.basic_attack_target, "近身怪");
}

#[tokio::test]
async fn a_free_player_starts_a_targeted_basic_attack() {
    // Arrange
    let no_control = None;

    // Act
    let (started, results, _) = targeted_attack_with_timer(no_control).await;

    // Assert
    assert!(started);
    assert_eq!(results, [ActionResultKind::Accepted]);
}
