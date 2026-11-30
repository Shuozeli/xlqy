use super::*;

fn entity(kind: &str, interaction: crate::ui::EntityInteraction, hp: i64) -> crate::ui::Entity {
    crate::ui::Entity {
        kind: kind.into(),
        interaction,
        hp,
        hp_max: 10,
        ..Default::default()
    }
}

#[test]
fn source_hover_priority_matches_the_original_client() {
    let enemy = entity("enemy", crate::ui::EntityInteraction::PassiveAttack, 10);
    let dead = crate::ui::Entity {
        name: "野兔".into(),
        ..entity("enemy", crate::ui::EntityInteraction::PassiveAttack, 0)
    };
    let talk = entity("npc", crate::ui::EntityInteraction::Talk, 1);
    let gather = entity("gather", crate::ui::EntityInteraction::Gather, 1);
    let player = entity("player", crate::ui::EntityInteraction::Unspecified, 1);
    assert_eq!(
        source_cursor_kind(false, None, None),
        SourceCursorKind::Move
    );
    assert_eq!(
        source_cursor_kind(false, Some(&enemy), None),
        SourceCursorKind::Attack
    );
    assert_eq!(
        source_cursor_kind(false, Some(&dead), None),
        SourceCursorKind::Pick
    );
    assert_eq!(
        source_cursor_kind(false, Some(&talk), None),
        SourceCursorKind::Talk
    );
    assert_eq!(
        source_cursor_kind(false, Some(&gather), None),
        SourceCursorKind::Pick
    );
    assert_eq!(
        source_cursor_kind(false, Some(&player), None),
        SourceCursorKind::Move
    );
    assert_eq!(
        source_cursor_kind(true, Some(&enemy), None),
        SourceCursorKind::Move
    );
    assert_eq!(
        source_cursor_kind(true, Some(&enemy), Some(crate::ui::ShopItemService::Repair)),
        SourceCursorKind::Repair
    );
}

#[test]
fn only_peelable_corpses_take_the_pick_hand() {
    // Arrange
    let listed = crate::ui::Entity {
        name: "白狼".into(),
        state: 8,
        ..entity("enemy", crate::ui::EntityInteraction::ActiveAttack, 0)
    };
    let unlisted = crate::ui::Entity {
        name: "恶蛆".into(),
        state: 8,
        ..entity("enemy", crate::ui::EntityInteraction::ActiveAttack, 0)
    };
    let unlisted_snapshot_corpse = crate::ui::Entity {
        name: "恶蛆".into(),
        ..entity("corpse", crate::ui::EntityInteraction::Unspecified, 0)
    };
    let live_listed = crate::ui::Entity {
        name: "白狼".into(),
        ..entity("enemy", crate::ui::EntityInteraction::ActiveAttack, 5)
    };

    // Act
    let kinds = [&listed, &unlisted, &unlisted_snapshot_corpse, &live_listed]
        .map(|target| source_cursor_kind(false, Some(target), None));

    // Assert
    assert_eq!(
        kinds,
        [
            SourceCursorKind::Pick,
            SourceCursorKind::Move,
            SourceCursorKind::Move,
            SourceCursorKind::Attack,
        ]
    );
}

#[test]
fn cursor_animation_honors_source_variable_step_durations() {
    let entry = serde_json::json!({
        "frames": [{}, {}, {}],
        "sequence": [0, 1, 2, 1],
        "step_durations_ms": [300.0, 80.0, 300.0, 80.0],
    });
    assert_eq!(animation_step(&entry, 0), 0);
    assert_eq!(animation_step(&entry, 299), 0);
    assert_eq!(animation_step(&entry, 300), 1);
    assert_eq!(animation_step(&entry, 380), 2);
    assert_eq!(animation_step(&entry, 680), 3);
    assert_eq!(animation_step(&entry, 760), 0);
}

#[test]
fn hover_box_finds_the_actor_under_the_pointer_in_y_down_screen_space() {
    // Arrange: camera at (1000, 1000); an actor 50 px below it on screen.
    let camera = bevy::prelude::Vec2::new(1000.0, 1000.0);

    // Act: pointer over the actor's body, 40 px above its feet.
    let hit = hover_distance(1000.0, 1050.0, camera, 400.0, 350.0 - 40.0);

    // Assert
    assert!(hit.is_some());
}

#[test]
fn hover_box_ignores_the_mirrored_position_above_the_camera() {
    // Arrange: the old y-up test matched the point mirrored about row 300.
    let camera = bevy::prelude::Vec2::new(1000.0, 1000.0);

    // Act
    let hit = hover_distance(1000.0, 1050.0, camera, 400.0, 250.0);

    // Assert
    assert!(hit.is_none());
}

#[test]
fn hover_box_rejects_points_beside_the_actor() {
    // Arrange
    let camera = bevy::prelude::Vec2::new(0.0, 0.0);

    // Act
    let hit = hover_distance(0.0, 0.0, camera, 400.0 + 40.0, 300.0 - 20.0);

    // Assert
    assert!(hit.is_none());
}
