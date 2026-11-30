use super::*;
use xlqy_core::{Entity, EntityInteraction};

#[test]
fn shift_ground_uses_source_cell_centers_without_owner_movement() {
    for (point, expected) in [
        ((0., 0.), (32, 16)),
        ((63., 31.), (32, 16)),
        ((64., 32.), (96, 48)),
        ((65535., 65535.), (65504, 65520)),
    ] {
        // Arrange / Act
        let command = pointer_command(true, "map", None, point);
        // Assert: a companion-only command, never ClientCommand::Movement.
        assert_eq!(
            command,
            Some(CompanionCommand::Move {
                map_id: "map".into(),
                x: expected.0,
                y: expected.1,
            })
        );
    }
}

#[test]
fn plain_click_and_malformed_coordinates_do_not_create_companion_commands() {
    // Arrange
    let invalid = [
        (f32::NAN, 0.),
        (0., f32::INFINITY),
        (-1., 32.),
        (65536., 0.),
    ];
    // Act / Assert
    for point in invalid {
        assert!(pointer_command(true, "map", None, point).is_none());
    }
    assert!(pointer_command(false, "map", None, (100., 100.)).is_none());
    assert!(pointer_command(true, "", None, (100., 100.)).is_none());
}

#[test]
fn shift_selects_source_attackable_entities_and_other_players() {
    for (kind, interaction) in [
        ("enemy", EntityInteraction::PassiveAttack),
        ("enemy", EntityInteraction::ActiveAttack),
        ("player", EntityInteraction::Unspecified),
    ] {
        // Arrange
        let target = Entity {
            id: "target-id".into(),
            kind: kind.into(),
            interaction,
            hp: 100,
            state: 1,
            ..Default::default()
        };
        // Act
        let command = pointer_command(true, "map", Some(&target), (0., 0.));
        // Assert
        assert_eq!(
            command,
            Some(CompanionCommand::Attack {
                map_id: "map".into(),
                target_id: "target-id".into(),
            })
        );
    }
}

#[test]
fn resources_dialogue_and_dead_objects_keep_their_normal_click_path() {
    for interaction in [
        EntityInteraction::Item,
        EntityInteraction::Dig,
        EntityInteraction::Gather,
        EntityInteraction::Talk,
        EntityInteraction::Unspecified,
    ] {
        // Arrange
        let target = Entity {
            id: "resource".into(),
            hp: 100,
            interaction,
            ..Default::default()
        };
        // Act
        let command = pointer_command(true, "map", Some(&target), (100., 100.));
        // Assert
        assert_eq!(command, None);
    }
    for (id, hp, state) in [("dead", 0, 1), ("dead", 100, 8), ("", 100, 1)] {
        let target = Entity {
            id: id.into(),
            hp,
            state,
            interaction: EntityInteraction::PassiveAttack,
            ..Default::default()
        };
        assert_eq!(pointer_command(true, "map", Some(&target), (0., 0.)), None);
    }
}

#[test]
fn plain_click_on_a_monster_publishes_the_owner_combat_object() {
    // Arrange
    let target = Entity {
        id: "enemy-id".into(),
        kind: "enemy".into(),
        interaction: EntityInteraction::PassiveAttack,
        hp: 100,
        state: 1,
        ..Default::default()
    };
    // Act
    let command = combat_object_command(false, true, "map", Some(&target));
    // Assert
    assert_eq!(
        command,
        Some(CompanionCommand::CombatObject {
            map_id: "map".into(),
            target_id: "enemy-id".into(),
        })
    );
}

#[test]
fn plain_click_elsewhere_clears_and_shift_or_no_companion_sends_nothing() {
    // Arrange
    let talk = Entity {
        id: "npc-id".into(),
        kind: "npc".into(),
        interaction: EntityInteraction::Talk,
        hp: 100,
        ..Default::default()
    };
    let clear = Some(CompanionCommand::CombatObject {
        map_id: "map".into(),
        target_id: String::new(),
    });
    // Act / Assert
    assert_eq!(combat_object_command(false, true, "map", None), clear);
    assert_eq!(
        combat_object_command(false, true, "map", Some(&talk)),
        clear
    );
    assert!(combat_object_command(true, true, "map", None).is_none());
    assert!(combat_object_command(false, false, "map", None).is_none());
    assert!(combat_object_command(false, true, "", None).is_none());
}
