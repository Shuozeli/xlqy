use super::*;

#[test]
fn only_actual_player_target_with_nonnegative_source_class_is_a_chaser() {
    for (targets_player, source_class, expected) in [
        (false, 5, false),
        (true, -1, false),
        (true, 0, true),
        (true, 5, true),
    ] {
        // Arrange
        let npcs = [Threat {
            targets_player,
            source_class,
            x: 0,
            y: 0,
        }];
        // Act
        let found = has_chaser(0, 0, &npcs);
        // Assert
        assert_eq!(found, expected);
    }
}

#[test]
fn original_isometric_distance_truncates_sqrt_before_800_comparison() {
    for (x, y, expected) in [
        (800, 0, true),
        (801, 0, false),
        (0, 400, true),
        (0, 401, false),
        (800, 1, true),
        (800, 21, false),
    ] {
        // Arrange
        let npcs = [Threat {
            targets_player: true,
            source_class: 0,
            x,
            y,
        }];
        // Act
        let found = has_chaser(0, 0, &npcs);
        // Assert
        assert_eq!(found, expected, "{x},{y}");
    }
}
