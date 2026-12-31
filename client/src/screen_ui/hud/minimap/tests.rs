use super::*;

#[test]
fn cursor_coordinates_use_the_source_hud_cell_units() {
    // Arrange: world (1000, 700) is HUD cell [7,10] in the original.
    let (world_x, world_y) = (1_000.0, 700.0);

    // Act
    let label = cursor_coordinate_label(world_x, world_y);

    // Assert
    assert_eq!(label.as_deref(), Some("[7,10]"));
}

#[test]
fn cursor_coordinates_truncate_and_clamp_negative_y() {
    // Arrange
    let (world_x, world_y) = (255.9, -10.0);

    // Act
    let label = cursor_coordinate_label(world_x, world_y);

    // Assert
    assert_eq!(label.as_deref(), Some("[1,0]"));
}

#[test]
fn npc_points_follow_original_action_colors() {
    let world = crate::ui::WorldSnapshot::default();
    for (interaction, expected) in [
        (
            crate::ui::EntityInteraction::Talk,
            egui::Color32::from_rgb(0, 255, 0),
        ),
        (
            crate::ui::EntityInteraction::PassiveAttack,
            egui::Color32::from_rgb(0, 0, 255),
        ),
        (
            crate::ui::EntityInteraction::ActiveAttack,
            egui::Color32::from_rgb(255, 0, 0),
        ),
    ] {
        let entity = crate::ui::Entity {
            kind: if interaction == crate::ui::EntityInteraction::Talk {
                "npc".into()
            } else {
                "enemy".into()
            },
            interaction,
            ..Default::default()
        };
        assert_eq!(
            source_entity_point_color(&world, &entity, 0),
            Some(expected)
        );
    }
}

#[test]
fn minimap_uses_purple_for_teammates_and_filters_state_two_to_teammates_only() {
    let mut world = crate::ui::WorldSnapshot::default();
    world.team.members.push(crate::ui::TeamMember {
        name: "队友甲".into(),
        ..Default::default()
    });
    let mate = crate::ui::Entity {
        kind: "player".into(),
        name: "队友甲".into(),
        ..Default::default()
    };
    let stranger = crate::ui::Entity {
        kind: "player".into(),
        name: "路人乙".into(),
        ..Default::default()
    };

    assert_eq!(
        source_entity_point_color(&world, &mate, 0),
        Some(egui::Color32::from_rgb(255, 0, 255))
    );
    assert_eq!(
        source_entity_point_color(&world, &stranger, 0),
        Some(egui::Color32::from_rgb(255, 255, 0))
    );
    assert_eq!(
        source_entity_point_color(&world, &mate, 2),
        Some(egui::Color32::from_rgb(255, 0, 255))
    );
    assert_eq!(source_entity_point_color(&world, &stranger, 2), None);
}

#[test]
fn minimap_hides_stealthed_non_teammates_but_keeps_stealthed_teammates() {
    let mut world = crate::ui::WorldSnapshot::default();
    world.team.members.push(crate::ui::TeamMember {
        name: "隐身队友".into(),
        ..Default::default()
    });
    let hidden_mate = crate::ui::Entity {
        kind: "player".into(),
        name: "隐身队友".into(),
        hidden: true,
        ..Default::default()
    };
    let hidden_enemy = crate::ui::Entity {
        kind: "player".into(),
        name: "隐身敌手".into(),
        hidden: true,
        ..Default::default()
    };

    assert_eq!(
        source_entity_point_color(&world, &hidden_mate, 0),
        Some(egui::Color32::from_rgb(255, 0, 255))
    );
    assert_eq!(source_entity_point_color(&world, &hidden_enemy, 0), None);
}

#[test]
fn minimap_skips_npcs_in_the_source_die_state() {
    // Arrange: SmallMap.cpp DrawPlayerPos skips `m_State == NPC_DIE` NPCs.
    let world = crate::ui::WorldSnapshot::default();
    let killed = crate::ui::Entity {
        kind: "enemy".into(),
        interaction: crate::ui::EntityInteraction::ActiveAttack,
        state: 8,
        hp: 0,
        hp_max: 100,
        ..Default::default()
    };
    let corpse = crate::ui::Entity {
        kind: "corpse".into(),
        interaction: crate::ui::EntityInteraction::PassiveAttack,
        ..Default::default()
    };
    let opened_chest = crate::ui::Entity {
        kind: "task".into(),
        interaction: crate::ui::EntityInteraction::Talk,
        state: 8,
        ..Default::default()
    };

    // Act
    let colors = [killed, corpse, opened_chest]
        .map(|entity| source_entity_point_color(&world, &entity, 0));

    // Assert
    assert_eq!(colors, [None, None, None]);
}

#[test]
fn points_and_pan_count_in_pixels_of_the_original_picture() {
    // Arrange: 杭州城, whose original picture is 800x600 and the enlarged one 2400x1800.
    let world = (12_800.0, 9_600.0);

    // Act
    let size = picture_size(world);

    // Assert
    assert_eq!(size, (800.0, 600.0));
}
