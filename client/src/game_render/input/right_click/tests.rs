use super::*;

#[test]
fn empty_current_slot_fails_closed() {
    // Arrange
    let world = xlqy_core::WorldSnapshot::default();

    // Act
    let command = skill_command(0, &world, Vec2::new(120.0, 240.0), None, None);

    // Assert
    assert_eq!(command, None);
}

#[test]
fn blank_world_right_click_repeats_current_skill_at_pointer() {
    // Arrange
    let mut world = xlqy_core::WorldSnapshot::default();
    world.quick_skill_ids[3] = "道家/剑术/003".into();

    // Act
    let command = skill_command(3, &world, Vec2::new(7212.4, 5499.6), None, None);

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
    let command = skill_command(1, &world, Vec2::new(999.0, 999.0), Some(&entity), None);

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

#[test]
fn blank_world_right_click_keeps_ui_locked_target_in_range() {
    // Arrange: hero at (1000, 1000), locked enemy at (1120, 1040) within 400x300.
    let mut world = xlqy_core::WorldSnapshot::default();
    world.char.x = 1000;
    world.char.y = 1000;
    world.quick_skill_ids[1] = "道家/剑术/001".into();
    world.entities.push(xlqy_core::Entity {
        id: "entity/enemy/locked".into(),
        kind: "enemy".into(),
        x: 1120,
        y: 1040,
        hp: 50,
        hp_max: 50,
        ..Default::default()
    });

    // Act: right-click on empty ground far from enemy, with locked_target_id set.
    let command = skill_command(
        1,
        &world,
        Vec2::new(1350.0, 1200.0),
        None,
        Some("entity/enemy/locked"),
    );

    // Assert
    assert_eq!(
        command,
        Some(xlqy_app::ClientCommand::UseSkill {
            skill_id: "道家/剑术/001".into(),
            target_id: "entity/enemy/locked".into(),
            target_x: 1120,
            target_y: 1040,
            client_action_id: 0,
        })
    );
}
