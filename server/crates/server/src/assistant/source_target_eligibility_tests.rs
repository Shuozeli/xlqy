use super::*;
use crate::{
    passability::{PassabilityMap, LOW_OBST, MAP_OBST},
    world::World,
};
use std::collections::HashMap;
use xlqy3_shared::models::{
    EntityInteraction, EntityKind, EntityState, NpcTemplate, PlayerState, SkillEntry,
};

fn enemy_world(classes: &[u8], cells: Vec<u16>) -> World {
    let mut passability = PassabilityMap::new();
    passability.insert_test_map("test", 32, 32, cells);
    let mut world = World::new(
        HashMap::new(),
        Default::default(),
        passability,
        Default::default(),
    );
    let mut spawns = Vec::new();
    for (index, raw_class) in classes.iter().enumerate() {
        let id = format!("class-{raw_class}-{index}");
        world.data_mut().npc_templates.insert(
            id.clone(),
            NpcTemplate {
                template_id: id.clone(),
                name: id.clone(),
                entity_kind: EntityKind::Enemy,
                interaction: EntityInteraction::PassiveAttack,
                source_action: 1,
                source_class: *raw_class,
                life_max: 100,
                ..Default::default()
            }
            .into(),
        );
        spawns.push((id, 1, 160 + index as u16 * 64, 48));
    }
    world.spawn_map("test", &spawns);
    world
}

fn player_at(x: u16, y: u16) -> PlayerState {
    PlayerState {
        name: "助手".into(),
        location: xlqy3_shared::models::PlayerLocation { map: "test".into(), x: x, y: y, ..Default::default() },
        pools: xlqy3_shared::models::PlayerPools { life: 100, ..Default::default() },
        derived: xlqy3_shared::models::DerivedStats { life_max: 100, ..Default::default() },
        ..Default::default()
    }
}

#[test]
fn raw_escape_checkboxes_reject_exact_classes_even_with_master_off() {
    // Arrange: source display grade folds 4 and 5, but attack rejection does not.
    let world = enemy_world(&[0, 1, 2, 3, 4, 5], vec![0; 32 * 32]);
    let mut player = player_at(96, 48);
    player.assistant_profile.config.escape = xlqy3_shared::assistant_escape::Config {
        enabled: false,
        green: true,
        blue: true,
        purple: true,
        gold: true,
    };

    // Act
    let observed = observe_world(&player, &world);

    // Assert
    let eligible: Vec<_> = observed
        .targets
        .iter()
        .filter(|target| target.source_attack_eligible)
        .map(|target| target.display_name.as_str())
        .collect();
    assert_eq!(eligible, ["class-0-0", "class-5-5"]);
    assert!(
        observed
            .targets
            .iter()
            .filter(|target| target.monster_grade == 5)
            .count()
            >= 2
    );
}

#[test]
fn current_source_action_controls_attack_acquisition() {
    // Arrange: semantic interaction may lag the mutable source action.
    let mut world = enemy_world(&[0], vec![0; 32 * 32]);
    let npc = &mut world.maps.get_mut("test").unwrap().npcs[0];
    npc.source_action = 0;
    let player = player_at(96, 48);

    // Act
    let observed = observe_world(&player, &world);

    // Assert
    assert_eq!(observed.targets.len(), 1);
    assert!(!observed.targets[0].source_dead);
    assert!(!observed.targets[0].source_attack_eligible);
}

#[test]
fn source_dead_state_blocks_attack_even_with_positive_life() {
    // Arrange: source checks NPC_DIE rather than inferring it from current HP.
    let mut world = enemy_world(&[0], vec![0; 32 * 32]);
    let npc = &mut world.maps.get_mut("test").unwrap().npcs[0];
    npc.state = EntityState::Dead;
    assert!(npc.hp > 0);
    let player = player_at(96, 48);

    // Act
    let observed = observe_world(&player, &world);

    // Assert
    assert_eq!(observed.targets.len(), 1);
    assert!(observed.targets[0].source_dead);
    assert!(observed.targets[0].life > 0);
    assert!(!observed.targets[0].source_attack_eligible);
}

#[test]
fn source_dead_skinnable_corpse_with_positive_hp_remains_skin_target() {
    // Arrange: the original peel check reads NPC_DIE, even if current HP is stale.
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let mut world = enemy_world(&[0], vec![0; 32 * 32]);
    world.data_mut().items = crate::items::ItemCatalogue::load(&data).unwrap();
    world.source_gathering =
        crate::gathering::SourceGatheringCatalogue::load(&data, &world.data.items).unwrap();
    let npc = &mut world.maps.get_mut("test").unwrap().npcs[0];
    std::sync::Arc::make_mut(&mut npc.template).name = "雪貂".into();
    npc.state = EntityState::Dead;
    npc.hp = 1;
    let mut player = player_at(96, 48);
    player.skills.push(SkillEntry {
        skill_id: "生活/剥取".into(),
        name: "剥取".into(),
        level: 3,
        ..Default::default()
    });

    // Act
    let observed = observe_world(&player, &world);
    let supports_skin = observed
        .targets
        .first()
        .is_some_and(|target| target.supports(ActivityKind::Skin));

    // Assert
    assert_eq!(observed.targets.len(), 1);
    assert_eq!(
        observed.targets[0].capability,
        TargetCapability::SkinnableCorpse
    );
    assert!(observed.targets[0].source_dead);
    assert_eq!(observed.targets[0].life, 1);
    assert!(supports_skin);
}

#[test]
fn normal_combat_acquisition_rejects_ineligible_targets() {
    // Arrange
    let runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let mut blocked = target("blocked", "绿怪", TargetCapability::Enemy, 1_010);
    blocked.source_attack_eligible = false;
    let allowed = target("allowed", "白怪", TargetCapability::Enemy, 1_020);
    let candidates = [blocked, allowed];

    // Act
    let selected = runtime.select_target(&player(), &candidates, None, false);

    // Assert
    assert_eq!(selected.unwrap().1.entity_id, "allowed");
}

#[test]
fn retained_combat_target_does_not_repeat_source_acquisition_check() {
    // Arrange: `m_AttNpc` remains selected after its first acquisition.
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let mut blocked = target("blocked", "绿怪", TargetCapability::Enemy, 1_010);
    blocked.source_attack_eligible = false;
    runtime.target = Some(TargetLease {
        entity_id: blocked.entity_id.clone(),
        activity: ActivityKind::Combat,
        acquired_at_ms: 0,
        last_observed_at_ms: 0,
    });
    let retained_candidates = [blocked];

    // Act
    let retained = runtime.select_target(&player(), &retained_candidates, None, false);

    // Assert
    assert_eq!(retained.unwrap().1.entity_id, "blocked");
}

#[test]
fn retained_source_dead_enemy_with_positive_hp_records_kill_and_stops_attacking() {
    // Arrange: NPC_DIE, not HP, ends a cached AutoAttack target in Assistant.cpp.
    let mut world = enemy_world(&[0], vec![0; 32 * 32]);
    let npc = &mut world.maps.get_mut("test").unwrap().npcs[0];
    npc.state = EntityState::Dead;
    assert!(npc.hp > 0);
    let observed = observe_world(&player_at(96, 48), &world);
    let dead = &observed.targets[0];
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    runtime.target = Some(TargetLease {
        entity_id: dead.entity_id.clone(),
        activity: ActivityKind::Combat,
        acquired_at_ms: 0,
        last_observed_at_ms: 0,
    });
    let mut actor = player();
    actor.map_id = "test".into();
    actor.x = 96;
    actor.y = 48;

    // Act
    let intents = runtime.tick(1, &actor, &observed.targets, &[skill("fire", 100)]);

    // Assert: this callback records the kill, clears the lease, and does not
    // cast or pursue a source-dead enemy even though its HP remains positive.
    assert_eq!(runtime.statistics.kills, 1);
    assert_eq!(runtime.statistics.named_kills[0].name, dead.display_name);
    assert!(runtime.target.is_none());
    assert!(!intents.iter().any(|intent| matches!(
        intent,
        Intent::UseSkill { .. } | Intent::NavigateToEntity { .. }
    )));
}

#[test]
fn source_pickup_precedes_cached_dead_combat_target_on_same_callback() {
    // Arrange: AutoPickItem returns before AutoAttack inspects m_AttNpc.
    let mut runtime = running(config(vec![
        activity(ActivityKind::Pickup),
        activity(ActivityKind::Combat),
    ]));
    let mut dead = target("dead", "山狼", TargetCapability::Enemy, 1_010);
    dead.source_dead = true;
    runtime.target = Some(TargetLease {
        entity_id: dead.entity_id.clone(),
        activity: ActivityKind::Combat,
        acquired_at_ms: 0,
        last_observed_at_ms: 0,
    });
    let drop = target("drop", "狼牙", TargetCapability::PickupItem, 1_001);

    // Act
    let intents = runtime.tick(1, &player(), &[dead, drop], &[]);

    // Assert
    assert!(
        matches!(intents.as_slice(), [Intent::PickupItem { drop_id, .. }] if drop_id == "drop"),
        "{intents:?}"
    );
    assert_eq!(runtime.statistics.kills, 0);
}

#[test]
fn source_pickup_completion_resumes_cached_dead_target_on_next_callback() {
    // Arrange: AutoPickItem never clears m_AttNpc, even when the NPC is dead.
    let mut runtime = running(config(vec![
        activity(ActivityKind::Pickup),
        activity(ActivityKind::Combat),
    ]));
    let mut dead = target("dead", "山狼", TargetCapability::Enemy, 1_010);
    dead.source_dead = true;
    runtime.target = Some(TargetLease {
        entity_id: dead.entity_id.clone(),
        activity: ActivityKind::Combat,
        acquired_at_ms: 0,
        last_observed_at_ms: 0,
    });
    let drop = target("drop", "狼牙", TargetCapability::PickupItem, 1_001);
    let pickup = runtime.tick(1, &player(), &[dead.clone(), drop], &[]);
    assert!(matches!(pickup.as_slice(), [Intent::PickupItem { .. }]));
    let action_id = runtime.pending_action_id.expect("pickup action");
    runtime.action_resolved(action_id, true, true, 1);

    // Act: the following OnNormal reaches AutoAttack's cached NPC_DIE branch.
    let intents = runtime.tick(1_001, &player(), &[dead], &[]);

    // Assert
    assert_eq!(runtime.statistics.kills, 1);
    assert_eq!(runtime.statistics.named_kills[0].name, "山狼");
    assert!(runtime.target.is_none());
    assert!(intents.is_empty(), "{intents:?}");
}

#[test]
fn source_support_skill_precedes_cached_dead_combat_target_on_same_callback() {
    // Arrange: AutoSkill succeeds before AutoAttack inspects m_AttNpc.
    let mut configured = config(vec![activity(ActivityKind::Combat)]);
    let mut support = configured.attack_skills[0].clone();
    support.quick_slot = Some(6);
    configured.support_skills.push(support);
    let mut runtime = running(configured);
    let mut dead = target("dead", "山狼", TargetCapability::Enemy, 1_010);
    dead.source_dead = true;
    runtime.target = Some(TargetLease {
        entity_id: dead.entity_id.clone(),
        activity: ActivityKind::Combat,
        acquired_at_ms: 0,
        last_observed_at_ms: 0,
    });
    let mut shield = skill("shield", 100);
    shield.offensive = false;

    // Act
    let intents = runtime.tick(1, &player(), &[dead], &[shield]);

    // Assert
    assert!(
        matches!(intents.as_slice(), [Intent::UseSkill { target_entity_id, skill_id, .. }]
        if target_entity_id == "player" && skill_id == "shield"),
        "{intents:?}"
    );
    assert_eq!(runtime.statistics.kills, 0);
    assert_eq!(
        runtime
            .target
            .as_ref()
            .map(|lease| lease.entity_id.as_str()),
        Some("dead")
    );
}

#[test]
fn source_charm_wait_preserves_cached_dead_target_for_later_kill_callback() {
    // Arrange: AutoUseItem("符") enters emUseItem but does not clear m_AttNpc.
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let mut dead = target("dead", "山狼", TargetCapability::Enemy, 1_010);
    dead.source_dead = true;
    runtime.target = Some(TargetLease {
        entity_id: dead.entity_id.clone(),
        activity: ActivityKind::Combat,
        acquired_at_ms: 0,
        last_observed_at_ms: 0,
    });
    runtime.begin_charm_use();
    for _ in 0..7 {
        runtime.finish_medicine_callback(false);
    }

    // Act: the first resumed OnNormal observes the same cached NPC_DIE.
    let intents = runtime.tick(1, &player(), &[dead], &[]);

    // Assert
    assert_eq!(runtime.statistics.kills, 1);
    assert_eq!(runtime.statistics.named_kills[0].name, "山狼");
    assert!(runtime.target.is_none());
    assert!(intents.is_empty(), "{intents:?}");
}

#[test]
fn source_attack_line_rejects_sampled_map_obstacle() {
    // Arrange: the i=32 sample at x=64 enters cell 1.
    let mut passability = PassabilityMap::new();
    let mut cells = vec![0; 8 * 4];
    cells[1] = MAP_OBST;
    passability.insert_test_map("test", 8, 4, cells);

    // Act
    let clear = passability.is_source_assistant_attack_line_clear("test", 32, 16, 128, 16);

    // Assert
    assert!(!clear);
}

#[test]
fn source_attack_line_allows_low_obstacle() {
    // Arrange: source CheckObst rejects MAP_OBST specifically.
    let mut passability = PassabilityMap::new();
    let mut low = vec![0; 8 * 4];
    low[1] = LOW_OBST;
    passability.insert_test_map("test", 8, 4, low);

    // Act
    let clear = passability.is_source_assistant_attack_line_clear("test", 32, 16, 128, 16);

    // Assert
    assert!(clear);
}

#[test]
fn source_attack_line_does_not_sample_the_endpoint() {
    // Arrange: the last i=88 sample is x=120, before cell 2 at x=128.
    let mut passability = PassabilityMap::new();
    let mut endpoint = vec![0; 8 * 4];
    endpoint[2] = MAP_OBST;
    passability.insert_test_map("test", 8, 4, endpoint);

    // Act
    let clear = passability.is_source_assistant_attack_line_clear("test", 32, 16, 128, 16);

    // Assert
    assert!(clear);
}

#[test]
fn source_attack_line_rejects_zero_distance() {
    // Arrange
    let mut passability = PassabilityMap::new();
    passability.insert_test_map("test", 8, 4, vec![0; 8 * 4]);

    // Act
    let clear = passability.is_source_assistant_attack_line_clear("test", 32, 16, 32, 16);

    // Assert
    assert!(!clear);
}

#[test]
fn source_attack_line_fails_closed_without_a_loaded_map() {
    // Arrange
    let passability = PassabilityMap::new();

    // Act
    let clear = passability.is_source_assistant_attack_line_clear("unknown", 32, 16, 128, 16);

    // Assert
    assert!(!clear);
}

#[test]
fn obstacle_rejection_is_applied_to_normal_world_observation() {
    // Arrange
    let mut cells = vec![0; 32 * 32];
    cells[1 + 1 * 32] = MAP_OBST;
    let world = enemy_world(&[0], cells);
    let player = player_at(32, 48);

    // Act
    let observed = observe_world(&player, &world);

    // Assert
    assert_eq!(observed.targets.len(), 1);
    assert!(!observed.targets[0].source_attack_eligible);
}
