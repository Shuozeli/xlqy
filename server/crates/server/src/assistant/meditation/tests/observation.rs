use super::*;
use crate::{items::ItemCatalogue, skills::SkillCatalogue, world::World};
use std::{collections::HashMap, path::Path, sync::OnceLock};
use xlqy3_shared::models::*;

fn items() -> &'static ItemCatalogue {
    static ITEMS: OnceLock<ItemCatalogue> = OnceLock::new();
    ITEMS.get_or_init(|| {
        ItemCatalogue::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")).unwrap()
    })
}

fn npc() -> NpcInstance {
    let mut world = World::new(
        HashMap::from([(
            "enemy".into(),
            NpcTemplate {
                name: "敌人".into(),
                source_class: 4,
                life_max: 100,
                ..Default::default()
            },
        )]),
        SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    world.spawn_map("测试", &[("enemy".into(), 1, 800, 0)]);
    world.maps.get_mut("测试").unwrap().npcs.remove(0)
}

#[test]
fn actual_npc_owner_name_is_not_equivalent_to_targeting_the_player_object() {
    for (name, kind, expected) in [
        ("玩家", NpcTargetKind::Player, true),
        ("玩家", NpcTargetKind::Pet, false),
        ("玩家", NpcTargetKind::Summon, false),
        ("其他玩家", NpcTargetKind::Player, false),
        ("", NpcTargetKind::Player, false),
    ] {
        // Arrange
        let player = PlayerState {
            name: "玩家".into(),
            location: xlqy3_shared::models::PlayerLocation {
                x: 0,
                y: 0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut npc = npc();
        npc.target_player = name.into();
        npc.target_kind = kind;
        // Act
        let observed = observe(
            &player,
            items(),
            &SkillCatalogue::default(),
            &[npc],
            true,
            false,
        );
        // Assert
        assert_eq!(observed.chaser_within_800, expected, "{name} {kind:?}");
    }
}

#[test]
fn companion_targeting_player_is_not_a_source_map_npc_chaser() {
    for (kind, expected) in [
        (EntityKind::Enemy, true),
        (EntityKind::Pet, false),
        (EntityKind::Summon, false),
    ] {
        // Arrange
        let player = PlayerState {
            name: "玩家".into(),
            ..Default::default()
        };
        let mut npc = npc();
        npc.entity_kind = kind;
        npc.target_kind = NpcTargetKind::Player;
        npc.target_player = player.name.clone();
        // Act
        let observed = observe(
            &player,
            items(),
            &SkillCatalogue::default(),
            &[npc],
            true,
            false,
        );
        // Assert
        assert_eq!(observed.chaser_within_800, expected);
    }
}

#[test]
fn authoritative_pose_and_prior_escape_decision_are_not_inferred_from_resource_levels() {
    for (state, pose, busy) in [
        (EntityState::Stand, Pose::Stand, false),
        (EntityState::MountedStand, Pose::Stand, false),
        (EntityState::Run, Pose::Run, false),
        (EntityState::MountedRun, Pose::Run, false),
        (EntityState::Sit, Pose::Sit, false),
        (EntityState::Magic, Pose::Other, true),
        (EntityState::Gather, Pose::Other, true),
        (EntityState::Dig, Pose::Other, true),
        (EntityState::Attack, Pose::Other, false),
    ] {
        // Arrange
        let player = PlayerState {
            actor: xlqy3_shared::models::ActorState {
                entity_state: state,
                ..Default::default()
            },
            ..Default::default()
        };
        // Act
        let observed = observe(
            &player,
            items(),
            &SkillCatalogue::default(),
            &[],
            false,
            true,
        );
        // Assert
        assert_eq!(observed.pose, pose);
        assert_eq!(observed.casting_or_gathering, busy);
        assert!(!observed.running);
        assert!(observed.escape_selected);
    }
}

#[test]
fn resource_and_pet_projection_use_the_real_equipped_pet_not_a_companion_owner_guess() {
    // Arrange
    let mut player = PlayerState {
        pools: xlqy3_shared::models::PlayerPools {
            life: 11,
            thew: 22,
            mana: 33,
            ..Default::default()
        },
        derived: xlqy3_shared::models::DerivedStats {
            life_max: 101,
            thew_max: 202,
            mana_max: 303,
            ..Default::default()
        },
        ..Default::default()
    };
    let definition = items()
        .definitions()
        .filter(|item| item.kind.source_id == 8)
        .min_by(|a, b| a.name.cmp(&b.name))
        .unwrap();
    let mut pet = items().new_slot(&definition.name, 1).unwrap();
    pet.pet_life = 17;
    let max = crate::crafting::source_pet_life_max(
        &pet,
        definition,
        Some(crate::pet_mount::test_rules_shared()),
    );
    player.inventory.equip[9] = Some(pet);
    // Act
    let observed = observe(
        &player,
        items(),
        &SkillCatalogue::default(),
        &[],
        true,
        false,
    );
    // Assert
    assert_eq!(
        observed.life,
        Vitals {
            current: 11,
            maximum: 101
        }
    );
    assert_eq!(
        observed.thew,
        Vitals {
            current: 22,
            maximum: 202
        }
    );
    assert_eq!(
        observed.mana,
        Vitals {
            current: 33,
            maximum: 303
        }
    );
    assert_eq!(
        observed.pet_life,
        Vitals {
            current: 17,
            maximum: max
        }
    );
}

#[test]
fn missing_unknown_or_non_pet_equipment_does_not_create_living_pet_vitals() {
    for slot in [
        None,
        Some(ItemSlot {
            kind: 8,
            name: "unknown".into(),
            pet_life: 17,
            ..Default::default()
        }),
        Some(items().new_slot("小还丹", 1).unwrap()),
    ] {
        // Arrange
        let mut player = PlayerState::default();
        player.inventory.equip[9] = slot;
        // Act
        let observed = observe(
            &player,
            items(),
            &SkillCatalogue::default(),
            &[],
            true,
            false,
        );
        // Assert
        assert_eq!(observed.pet_life, Vitals::default());
    }
}
