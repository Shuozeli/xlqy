use bevy::prelude::Vec2;

use super::*;

#[test]
fn empty_current_slot_fails_closed() {
    // Arrange
    let world = xlqy_core::WorldSnapshot::default();

    // Act
    let command = skill_command(0, &world, Vec2::new(120.0, 240.0), None);

    // Assert
    assert_eq!(command, None);
}

#[test]
fn blank_world_right_click_repeats_current_skill_at_pointer() {
    // Arrange
    let mut world = xlqy_core::WorldSnapshot::default();
    world.quick_skill_ids[3] = "道家/剑术/003".into();

    // Act
    let command = skill_command(3, &world, Vec2::new(7212.4, 5499.6), None);

    // Assert
    assert_eq!(
        command,
        Some(xlqy_app::ClientCommand::UseSkill {
            skill_id: "道家/剑术/003".into(),
            target_id: String::new(),
            target_x: 7212,
            target_y: 5500,
            client_action_id: 0,
        })
    );
}

#[test]
fn entity_right_click_uses_stable_target_identity_and_position() {
    // Arrange
    let mut world = xlqy_core::WorldSnapshot::default();
    world.quick_skill_ids[1] = "道家/剑术/001".into();
    let entity = xlqy_core::Entity {
        id: "entity/enemy/selected".into(),
        kind: "enemy".into(),
        x: 260,
        y: 248,
        ..Default::default()
    };

    // Act
    let command = skill_command(1, &world, Vec2::new(999.0, 999.0), Some(&entity));

    // Assert
    assert_eq!(
        command,
        Some(xlqy_app::ClientCommand::UseSkill {
            skill_id: "道家/剑术/001".into(),
            target_id: "entity/enemy/selected".into(),
            target_x: 260,
            target_y: 248,
            client_action_id: 0,
        })
    );
}
