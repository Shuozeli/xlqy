use super::super::*;
use crate::{skills::SkillCatalogue, world::World};
use std::collections::HashMap;
use xlqy3_shared::models::*;

fn npc() -> NpcInstance {
    let mut world = World::new(
        HashMap::from([(
            "enemy".into(),
            NpcTemplate {
                name: "被观察对象".into(),
                source_class: 4,
                life_max: 100,
                ..Default::default()
            },
        )]),
        SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    world.spawn_map("测试", &[("enemy".into(), 1, 700, 0)]);
    world.maps.get_mut("测试").unwrap().npcs.remove(0)
}

#[test]
fn all_raw_classes_match_thresholds_not_exact_colors_or_attack_target() {
    for class in [0, 1, 2, 3, 4, 5, 255] {
        // Arrange
        let mut npc = npc();
        std::sync::Arc::make_mut(&mut npc.template).source_class = class;
        npc.target_player.clear();
        // Act
        let observed = observe(&PlayerState::default(), &[npc], true);
        // Assert
        let expected = [class >= 1, class >= 2, class >= 3, class >= 4];
        assert_eq!(observed.within_700, expected);
        assert_eq!(observed.within_800, expected);
    }
}

#[test]
fn get_boss_distance_uses_floored_isometric_700_and_800_boundaries() {
    for (x, y, near700, near800) in [
        (700, 1, true, true),
        (701, 0, false, true),
        (0, 350, true, true),
        (0, 351, false, true),
        (800, 1, false, true),
        (801, 0, false, false),
        (0, 400, false, true),
        (0, 401, false, false),
    ] {
        // Arrange
        let mut npc = npc();
        npc.x = x;
        npc.y = y;
        // Act
        let observed = observe(&PlayerState::default(), &[npc], true);
        // Assert
        assert_eq!(observed.within_700, [near700; 4], "{x},{y}");
        assert_eq!(observed.within_800, [near800; 4], "{x},{y}");
    }
}

#[test]
fn source_list_excludes_companions_but_does_not_invent_alive_or_hostile_filters() {
    for (kind, expected) in [
        (EntityKind::Enemy, true),
        (EntityKind::TaskObject, true),
        (EntityKind::FriendlyNpc, true),
        (EntityKind::Player, false),
        (EntityKind::Pet, false),
        (EntityKind::Summon, false),
    ] {
        // Arrange
        let mut npc = npc();
        npc.entity_kind = kind;
        npc.hp = 0;
        npc.state = EntityState::Dead;
        npc.target_player.clear();
        // Act
        let observed = observe(&PlayerState::default(), &[npc], true);
        // Assert
        assert_eq!(observed.within_700, [expected; 4]);
    }
}

#[test]
fn actual_pose_controls_busy_gate_and_random_destination_reuse() {
    for (pose, moving, busy) in [
        (EntityState::Stand, false, false),
        (EntityState::MountedStand, false, false),
        (EntityState::Run, true, false),
        (EntityState::MountedRun, true, false),
        (EntityState::Magic, false, true),
        (EntityState::Gather, false, true),
        (EntityState::Dig, false, true),
        (EntityState::Sit, false, false),
    ] {
        // Arrange
        let player = PlayerState {
            actor: xlqy3_shared::models::ActorState {
                entity_state: pose,
                dead: true,
                ..Default::default()
            },
            ..Default::default()
        };
        // Act
        let observed = observe(&player, &[], false);
        // Assert
        assert_eq!(observed.moving, moving);
        assert_eq!(observed.casting_or_gathering, busy);
        assert!(observed.dead);
        assert!(!observed.running);
    }
}
