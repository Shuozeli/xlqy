//! The 日志 ring buffer is versioned durable storage inside the player save.
#![cfg(test)]

use super::*;
use xlqy3_shared::player_log::{PlayerLogCategory, PlayerLogEntry};

fn saved_with_log() -> serde_json::Value {
    let mut player = PlayerState {
        name: "日志保存".into(),
        ..Default::default()
    };
    player
        .event_log
        .push(PlayerLogEntry::kill("野猪", "杭州城", 40), 1_000);
    player
        .event_log
        .push(PlayerLogEntry::upgrade("青铜剑", true, 1, 2, 300), 2_000);
    serde_json::from_str(&encode_player(&player).unwrap()).unwrap()
}

#[test]
fn event_log_survives_a_player_save_round_trip() {
    // Arrange
    let encoded = serde_json::to_string(&saved_with_log()).unwrap();

    // Act
    let (loaded, migrated) = decode_player(&encoded).unwrap();

    // Assert
    assert!(!migrated);
    assert_eq!(loaded.event_log.len(), 2);
    assert_eq!(loaded.event_log.last_seq(), 2);
    let page = loaded.event_log.page(0, 10, PlayerLogCategory::All);
    assert_eq!(
        page.entries[0].text(),
        "强化青铜剑成功：1星→2星，花费300金钱"
    );
    assert_eq!(page.entries[1].subject, "野猪");
}

#[test]
fn version_nine_save_without_event_log_migrates_to_an_empty_log() {
    // Arrange
    let mut old = saved_with_log();
    old["version"] = serde_json::json!(9);
    old["player"].as_object_mut().unwrap().remove("event_log");

    // Act
    let (loaded, migrated) = decode_player(&serde_json::to_string(&old).unwrap()).unwrap();

    // Assert
    assert!(migrated);
    assert!(loaded.event_log.is_empty());
}

#[test]
fn current_save_missing_the_event_log_fails_closed() {
    // Arrange
    let mut current = saved_with_log();
    current["player"]
        .as_object_mut()
        .unwrap()
        .remove("event_log");

    // Act
    let result = decode_player(&serde_json::to_string(&current).unwrap());

    // Assert
    assert!(result
        .unwrap_err()
        .to_string()
        .contains("missing the player event log"));
}

#[test]
fn unknown_event_log_version_fails_the_player_load() {
    // Arrange
    let mut future = saved_with_log();
    future["player"]["event_log"]["schema_version"] = serde_json::json!(7);

    // Act
    let result = decode_player(&serde_json::to_string(&future).unwrap());

    // Assert
    let error = format!("{:#}", result.unwrap_err());
    assert!(
        error.contains("unsupported player event log version 7"),
        "{error}"
    );
}
