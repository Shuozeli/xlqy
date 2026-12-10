use super::*;
use crate::world::MapInstance;
use std::collections::HashMap;
use std::sync::Arc;
use xlqy3_shared::models::{
    EntityInteraction, EntityKind, EntityState, NpcInstance, NpcTargetKind, NpcTemplate,
};

const MAP: &str = "强制攻击测试图";
const ATTACKER: &str = "攻击者";

fn data() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

fn world(pk_mode: u8) -> World {
    let mut passability = crate::passability::PassabilityMap::new();
    passability.insert_test_map(MAP, 64, 64, vec![0; 64 * 64]);
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        passability,
        crate::mounts::MountCatalogue::load(&data()).expect("mounts"),
    );
    let mut map = MapInstance::new(MAP.into());
    map.pk_mode = pk_mode;
    world.maps.insert(MAP.into(), map);
    world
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

fn player(name: &str, x: u16, y: u16) -> PlayerState {
    PlayerState {
        name: name.into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: MAP.into(),
            x: x,
            y: y,
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            level: 40,
            ..Default::default()
        },
        pools: xlqy3_shared::models::PlayerPools {
            life: 1_000,
            ..Default::default()
        },
        derived: xlqy3_shared::models::DerivedStats {
            life_max: 1_000,
            ..Default::default()
        },
        actor: xlqy3_shared::models::ActorState {
            entity_state: EntityState::Stand,
            ..Default::default()
        },
        ..Default::default()
    }
}

fn east() -> u8 {
    crate::movement::source_direction_from_vector(100, 0)
}

#[test]
fn forced_swing_hits_the_monster_it_faces_inside_the_melee_box() {
    // Arrange
    let mut world = world(0);
    let map = world.maps.get_mut(MAP).unwrap();
    map.npcs.push(monster("behind", 900, 1_000));
    map.npcs.push(monster("ahead", 1_100, 1_000));
    map.npcs.push(monster("too-far", 1_300, 1_000));
    let attacker = player(ATTACKER, 1_000, 1_000);

    // Act
    let victim = world.forced_attack_victim(&attacker, east());

    // Assert
    assert_eq!(victim.as_deref(), Some("ahead"));
}

#[test]
fn forced_swing_at_empty_ground_has_no_victim() {
    // Arrange
    let mut world = world(3);
    world
        .maps
        .get_mut(MAP)
        .unwrap()
        .npcs
        .push(monster("behind", 900, 1_000));
    let attacker = player(ATTACKER, 1_000, 1_000);

    // Act
    let victim = world.forced_attack_victim(&attacker, east());

    // Assert
    assert_eq!(victim, None);
}

#[test]
fn forced_swing_prefers_the_monster_over_a_player() {
    // Arrange
    let mut world = world(3);
    world
        .maps
        .get_mut(MAP)
        .unwrap()
        .npcs
        .push(monster("ahead", 1_120, 1_000));
    let bystander = player("路人", 1_060, 1_000);
    world.online.insert(bystander.name.clone(), bystander);
    let attacker = player(ATTACKER, 1_000, 1_000);

    // Act
    let victim = world.forced_attack_victim(&attacker, east());

    // Assert
    assert_eq!(victim.as_deref(), Some("ahead"));
}

#[test]
fn forced_swing_hits_a_player_the_pk_gate_allows() {
    // Arrange: map mode 3 lets players within 10 levels fight.
    let mut world = world(3);
    let bystander = player("路人", 1_060, 1_000);
    world.online.insert(bystander.name.clone(), bystander);
    let attacker = player(ATTACKER, 1_000, 1_000);
    world.online.insert(attacker.name.clone(), attacker.clone());

    // Act
    let victim = world.forced_attack_victim(&attacker, east());

    // Assert
    assert_eq!(victim, Some(player_entity_id("路人")));
}

#[test]
fn forced_swing_spares_a_player_the_pk_gate_refuses() {
    // Arrange: map mode 0 (a city) never allows PK.
    let mut world = world(0);
    let bystander = player("路人", 1_060, 1_000);
    world.online.insert(bystander.name.clone(), bystander);
    let attacker = player(ATTACKER, 1_000, 1_000);
    world.online.insert(attacker.name.clone(), attacker.clone());

    // Act
    let victim = world.forced_attack_victim(&attacker, east());

    // Assert
    assert_eq!(victim, None);
}
