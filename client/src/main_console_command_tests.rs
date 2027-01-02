use super::{
    combat_skill_ids, entity_interaction, typed_console_equipment, typed_console_item_use,
};

#[test]
fn zero_hp_live_treasure_does_not_route_to_floor_pickup_or_peeling() {
    // Arrange
    let chest = xlqy_core::Entity {
        kind: "task".into(),
        hp: 0,
        interaction: xlqy_core::EntityInteraction::Item,
        ..Default::default()
    };
    // Act
    let action = entity_interaction(&chest);
    // Assert
    assert_eq!(action, Some("open-treasure"));
}

#[test]
fn item_use_preserves_the_requested_bag_slot() {
    assert_eq!(
        typed_console_item_use(&["use", "11"]),
        Some(xlqy_app::ClientCommand::UseBagItem { bag_slot: 11 })
    );
    assert_eq!(
        typed_console_item_use(&["use", "999"]),
        Some(xlqy_app::ClientCommand::UseBagItem { bag_slot: 999 })
    );
    assert_eq!(typed_console_item_use(&["use", "1000"]), None);
    assert_eq!(typed_console_item_use(&["use", "not-a-slot"]), None);
}

#[test]
fn equipment_commands_preserve_the_requested_slots() {
    assert_eq!(
        typed_console_equipment(&["unequip", "7"]),
        Some(xlqy_app::ClientCommand::Unequip {
            equip_slot: xlqy_core::EquipSlot::Weapon,
        })
    );
    assert_eq!(
        typed_console_equipment(&["equip", "11"]),
        Some(xlqy_app::ClientCommand::Equip { bag_slot: 11 })
    );
    assert_eq!(typed_console_equipment(&["unequip", "10"]), None);
    assert_eq!(
        typed_console_equipment(&["equip", "999"]),
        Some(xlqy_app::ClientCommand::Equip { bag_slot: 999 })
    );
    assert_eq!(typed_console_equipment(&["equip", "1000"]), None);
}

#[test]
fn task_objects_route_by_typed_resource_interaction() {
    // Arrange
    let lotus = xlqy_core::Entity {
        kind: "task".into(),
        interaction: xlqy_core::EntityInteraction::Gather,
        ..Default::default()
    };
    let ore = xlqy_core::Entity {
        kind: "task".into(),
        interaction: xlqy_core::EntityInteraction::Dig,
        ..Default::default()
    };

    // Act
    let lotus_action = entity_interaction(&lotus);
    let ore_action = entity_interaction(&ore);

    // Assert
    assert_eq!(lotus_action, Some("harvest"));
    assert_eq!(ore_action, Some("harvest"));
}

#[test]
fn dead_enemy_routes_to_peeling_before_its_source_attack_interaction() {
    // Arrange
    let corpse = xlqy_core::Entity {
        name: "野兔".into(),
        kind: "corpse".into(),
        interaction: xlqy_core::EntityInteraction::PassiveAttack,
        ..Default::default()
    };

    // Act
    let action = entity_interaction(&corpse);

    // Assert
    assert_eq!(action, Some("skin"));
}

#[test]
fn combat_skill_ids_list_only_castable_learned_skills() {
    // Arrange: a level-zero learned skill (assign_quick_skill refuses it,
    // "Level-zero skill cannot enter quick bar") beside a level-one one.
    let mut world = xlqy_core::WorldSnapshot::default();
    world.skill_defs = std::sync::Arc::new(
        ["道家/剑术/001", "道家/剑术/002"]
            .map(|id| xlqy_core::SkillDef {
                skill_id: id.into(),
                page: 1,
                ..Default::default()
            })
            .to_vec(),
    );
    world.skills.push(xlqy_core::SkillEntry {
        skill_id: "道家/剑术/001".into(),
        level: 0,
        ..Default::default()
    });
    world.skills.push(xlqy_core::SkillEntry {
        skill_id: "道家/剑术/002".into(),
        level: 1,
        ..Default::default()
    });

    // Act
    let ids = combat_skill_ids(&world);

    // Assert
    assert_eq!(ids, ["道家/剑术/002"]);
}
