//! Batch 4 赛季/成就 state and the 周活跃 counters are versioned durable
//! storage inside the player save.
#![cfg(test)]

use super::*;

fn player_with_goals() -> PlayerState {
    let mut player = PlayerState {
        name: "赛季保存".into(),
        ..Default::default()
    };
    player.goals.season_id = 1;
    player.goals.season_points = 1_234;
    player.goals.season_claimed = 0b1011;
    player.goals.cycle_total = 77;
    player.goals.maze_clears = 1;
    player.goals.maze_day = 20_776;
    player.goals.reach("tower_10", 20_776);
    player.welfare.week_points = 340;
    player.welfare.week_chests_claimed = 0b1;
    player
}

#[test]
fn goals_and_weekly_counters_survive_a_player_save_round_trip() {
    // Arrange
    let player = player_with_goals();
    let encoded = encode_player(&player).unwrap();

    // Act
    let (loaded, migrated) = decode_player(&encoded).unwrap();

    // Assert
    assert!(!migrated);
    assert_eq!(loaded.goals, player.goals);
    assert_eq!(loaded.welfare.week_points, 340);
    assert_eq!(loaded.welfare.week_chests_claimed, 1);
}

#[test]
fn a_save_without_goals_decodes_as_the_default() {
    // Arrange
    let mut value: serde_json::Value =
        serde_json::from_str(&encode_player(&player_with_goals()).unwrap()).unwrap();
    value["player"].as_object_mut().unwrap().remove("goals");
    let welfare = value["player"]["welfare"].as_object_mut().unwrap();
    welfare.remove("week_points");
    welfare.remove("week_chests_claimed");

    // Act
    let (loaded, _) = decode_player(&value.to_string()).unwrap();

    // Assert
    assert_eq!(loaded.goals, xlqy3_shared::goals::GoalsState::default());
    assert_eq!(loaded.welfare.week_points, 0);
}

#[test]
fn unknown_goals_schema_version_fails_closed() {
    // Arrange
    let mut value: serde_json::Value =
        serde_json::from_str(&encode_player(&player_with_goals()).unwrap()).unwrap();
    value["player"]["goals"]["schema_version"] = serde_json::json!(7);

    // Act
    let result = decode_player(&value.to_string());

    // Assert
    assert!(result.is_err());
}

#[test]
fn unknown_goals_field_fails_closed() {
    // Arrange
    let mut value: serde_json::Value =
        serde_json::from_str(&encode_player(&player_with_goals()).unwrap()).unwrap();
    value["player"]["goals"]["bonus"] = serde_json::json!(1);

    // Act
    let result = decode_player(&value.to_string());

    // Assert
    assert!(result.is_err());
}

#[test]
fn out_of_range_weekly_chests_fail_closed() {
    // Arrange
    let mut value: serde_json::Value =
        serde_json::from_str(&encode_player(&player_with_goals()).unwrap()).unwrap();
    value["player"]["welfare"]["week_chests_claimed"] = serde_json::json!(8);

    // Act
    let result = decode_player(&value.to_string());

    // Assert
    assert!(result.is_err());
}
