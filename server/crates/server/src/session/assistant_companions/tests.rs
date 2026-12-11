use super::*;
use crate::assistant::{
    self, ActivityConfig, ActivityKind, Config, Intent, Runtime, SkillObservation, SkillSlot,
    StopReason,
};
use std::collections::HashMap;
use xlqy3_shared::models::{EntityState, NpcTemplate};

fn fixture() -> (World, PlayerState, CompanionTarget) {
    let player = PlayerState {
        name: "owner".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: "test".into(),
            x: 100,
            y: 100,
            ..Default::default()
        },
        pools: xlqy3_shared::models::PlayerPools {
            life: 100,
            ..Default::default()
        },
        derived: xlqy3_shared::models::DerivedStats {
            life_max: 100,
            ..Default::default()
        },
        actor: xlqy3_shared::models::ActorState {
            entity_state: EntityState::Stand,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut passability = crate::passability::PassabilityMap::new();
    passability.insert_test_map(&player.location.map, 64, 64, vec![0; 64 * 64]);
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        passability,
        crate::mounts::MountCatalogue::default(),
    );
    world.data_mut().npc_templates.insert(
        "enemy".into(),
        NpcTemplate {
            template_id: "enemy".into(),
            name: "enemy".into(),
            entity_kind: EntityKind::Enemy,
            interaction: EntityInteraction::PassiveAttack,
            source_action: 1,
            life_max: 100,
            ..Default::default()
        }
        .into(),
    );
    world.spawn_map(&player.location.map, &[("enemy".into(), 1, 110, 100)]);
    let map = world.maps.get_mut(&player.location.map).unwrap();
    for (id, kind, owner, hp) in [
        ("pet", EntityKind::Pet, "owner", 100),
        ("summon", EntityKind::Summon, "owner", 100),
        ("other-pet", EntityKind::Pet, "other", 100),
        ("dead-pet", EntityKind::Pet, "owner", 0),
    ] {
        let mut npc = map.npcs[0].clone();
        npc.id = id.into();
        npc.entity_kind = kind;
        npc.owner_name = owner.into();
        npc.hp = hp;
        npc.owned_target_id = "previous".into();
        map.npcs.push(npc);
    }
    let mut runtime = Runtime::default();
    runtime
        .start_at(
            7,
            0,
            Config {
                activities: vec![ActivityConfig {
                    kind: ActivityKind::Combat,
                    enabled: true,
                    filter: Default::default(),
                }],
                attack_skills: Vec::new(),
                support_skills: Vec::new(),
            },
            1_000,
        )
        .unwrap();
    let observation = assistant::observe_world(&player, &world);
    assert!(observation.player.has_living_companions);
    let intents = runtime.tick(
        1_000,
        &observation.player,
        &observation.targets,
        &observation.skills,
    );
    let token = intents
        .iter()
        .find_map(|intent| match intent {
            Intent::CoordinateCompanions { token } => Some(token.clone()),
            _ => None,
        })
        .expect("real observation produces companion coordination");
    world
        .assistant_runtimes
        .insert(player.name.clone(), runtime);
    (world, player, token)
}

#[test]
fn assistant_companions_assigns_only_living_owned_pet_and_summon() {
    // Arrange
    let (mut world, player, token) = fixture();
    let before = world.maps[&player.location.map].npcs.clone();
    // Act
    let changed = apply(&mut world, &player, &token);
    // Assert: assigning a target neither fabricates damage nor moves actors.
    assert_eq!(changed, 2);
    let after = &world.maps[&player.location.map].npcs;
    assert_eq!(before.len(), after.len());
    for (before, after) in before.iter().zip(after) {
        assert_eq!(
            (before.hp, before.x, before.y, before.state),
            (after.hp, after.x, after.y, after.state)
        );
        assert_eq!(
            &after.owned_target_id,
            if ["pet", "summon"].contains(&after.id.as_str()) {
                &token.target_entity_id
            } else {
                &before.owned_target_id
            }
        );
    }
}

#[test]
fn assistant_companions_rejects_stale_or_invalid_assignment() {
    for reason in [
        "run",
        "revision",
        "target",
        "map",
        "dead-owner",
        "zero-life",
        "stopped",
        "dead-target",
        "friendly-target",
        "other-owner",
        "missing-map",
    ] {
        // Arrange
        let (mut world, mut player, mut token) = fixture();
        match reason {
            "run" => token.run_id += 1,
            "revision" => token.revision += 1,
            "target" => token.target_entity_id = "missing".into(),
            "map" => player.location.map = "elsewhere".into(),
            "dead-owner" => player.actor.dead = true,
            "zero-life" => player.pools.life = 0,
            "stopped" => {
                world
                    .assistant_runtimes
                    .get_mut(&player.name)
                    .unwrap()
                    .stop(StopReason::UserRequested);
            }
            "dead-target" => world.maps.get_mut(&player.location.map).unwrap().npcs[0].hp = 0,
            "friendly-target" => {
                world.maps.get_mut(&player.location.map).unwrap().npcs[0].entity_kind =
                    EntityKind::Pet
            }
            "other-owner" => player.name = "other".into(),
            "missing-map" => {
                world.maps.remove(&player.location.map);
            }
            _ => unreachable!(),
        }
        // Act
        let changed = apply(&mut world, &player, &token);
        // Assert
        assert_eq!(changed, 0, "{reason}");
        for map in world.maps.values() {
            for npc in &map.npcs {
                if ["pet", "summon", "other-pet", "dead-pet"].contains(&npc.id.as_str()) {
                    assert_eq!(npc.owned_target_id, "previous", "{reason}");
                }
            }
        }
    }
}

#[test]
fn assistant_companions_repeating_same_assignment_is_idempotent() {
    // Arrange
    let (mut world, player, token) = fixture();
    assert_eq!(apply(&mut world, &player, &token), 2);
    // Act
    let changed = apply(&mut world, &player, &token);
    // Assert
    assert_eq!(changed, 0);
}

#[test]
fn assistant_companions_keep_the_source_target_inside_city_ground() {
    // Arrange: source AutoAttack assigns both companions without a city test.
    let (mut world, player, token) = fixture();
    world.data_mut().passability.insert_test_map_with_city(
        &player.location.map,
        64,
        64,
        vec![0; 64 * 64],
        [[320, 128], [128, 320], [320, 512], [512, 320]],
    );
    let enemy = &mut world.maps.get_mut(&player.location.map).unwrap().npcs[0];
    enemy.x = 320;
    enemy.y = 320;
    assert!(world
        .data
        .passability
        .source_city_contains(&player.location.map, 320, 320));
    // Act
    let changed = apply(&mut world, &player, &token);
    // Assert
    assert_eq!(changed, 2);
    assert_eq!(
        &world.maps[&player.location.map].npcs[1].owned_target_id,
        &token.target_entity_id
    );
    assert_eq!(
        &world.maps[&player.location.map].npcs[2].owned_target_id,
        &token.target_entity_id
    );
}

fn exhaust_target(world: &mut World, player: &PlayerState) -> crate::assistant::CompanionRelease {
    let mut runtime = Runtime::default();
    runtime
        .start_at(
            7,
            0,
            Config {
                activities: vec![ActivityConfig {
                    kind: ActivityKind::Combat,
                    enabled: true,
                    filter: Default::default(),
                }],
                attack_skills: vec![SkillSlot {
                    disabled: false,
                    quick_slot: Some(0),
                    min_interval_ms: 0,
                    min_nearby_targets: 1,
                    target_life_below_percent: 100,
                    actor_life_above_percent: 0,
                    actor_mana_above_percent: 0,
                    actor_thew_above_percent: 0,
                    boss_only: false,
                    require_buff_absent: String::new(),
                }],
                support_skills: Vec::new(),
            },
            1_000,
        )
        .unwrap();
    let mut observation = assistant::observe_world(player, world);
    observation.player.quick_skill_ids[0] = "fire".into();
    observation.skills = vec![SkillObservation {
        skill_id: "fire".into(),
        active_castable: true,
        offensive: true,
        requires_enemy_target: false,
        ready: true,
        resources_available: true,
        target_range_x: 100,
        target_range_y: 100,
        aoe_range_x: 100,
        aoe_range_y: 100,
    }];
    for attempt in 0..50_u64 {
        let now_ms = 1_000 + attempt * 1_000;
        let intents = runtime.tick(
            now_ms,
            &observation.player,
            &observation.targets,
            &observation.skills,
        );
        assert!(intents
            .iter()
            .any(|intent| matches!(intent, Intent::UseSkill { .. })));
        let action_id = runtime.pending_action_id.expect("issued attack");
        runtime.action_resolved(action_id, true, true, now_ms);
    }
    let intents = runtime.tick(
        51_000,
        &observation.player,
        &observation.targets,
        &observation.skills,
    );
    let token = intents
        .into_iter()
        .find_map(|intent| match intent {
            Intent::ReleaseCompanions { token } => Some(token),
            _ => None,
        })
        .expect("source exhaustion release");
    world
        .assistant_runtimes
        .insert(player.name.clone(), runtime);
    token
}

#[test]
fn exhausted_target_release_clears_only_matching_owned_companions() {
    // Arrange
    let (mut world, player, _) = fixture();
    let target_id = world.maps[&player.location.map].npcs[0].id.clone();
    let token = exhaust_target(&mut world, &player);
    assert_eq!(token.target_entity_id, target_id);
    for npc in &mut world.maps.get_mut(&player.location.map).unwrap().npcs {
        if matches!(npc.entity_kind, EntityKind::Pet | EntityKind::Summon) {
            npc.owned_target_id.clone_from(&target_id);
        }
    }

    // Act
    let changed = release(&mut world, &player, &token);

    // Assert: source clears both owned object pointers, including an actor that
    // died after assignment; another player's target is never changed.
    assert_eq!(changed, 3);
    for npc in &world.maps[&player.location.map].npcs {
        if ["pet", "summon", "dead-pet"].contains(&npc.id.as_str()) {
            assert!(npc.owned_target_id.is_empty(), "{}", npc.id);
        } else if npc.id == "other-pet" {
            assert_eq!(npc.owned_target_id, target_id);
        }
    }
}

#[test]
fn exhausted_target_release_rejects_stale_runtime_identity() {
    // Arrange
    let (mut world, player, _) = fixture();
    let mut token = exhaust_target(&mut world, &player);
    let before: Vec<_> = world.maps[&player.location.map]
        .npcs
        .iter()
        .map(|npc| (npc.id.clone(), npc.owned_target_id.clone()))
        .collect();
    token.revision += 1;

    // Act
    let changed = release(&mut world, &player, &token);

    // Assert
    assert_eq!(changed, 0);
    assert_eq!(
        world.maps[&player.location.map]
            .npcs
            .iter()
            .map(|npc| (npc.id.clone(), npc.owned_target_id.clone()))
            .collect::<Vec<_>>(),
        before
    );
}
