//! Durable statistics use versioned typed storage, never connection state.
#![cfg(test)]

use super::*;
use xlqy3_shared::models::AssistantNamedCount;

fn envelope() -> serde_json::Value {
    let mut player = PlayerState {
        name: "统计保存".into(),
        ..Default::default()
    };
    player.assistant_profile.config_revision = 27;
    player.assistant_profile.statistics.counters.running_ms = 17_000;
    player.assistant_profile.statistics.counters.experience = -31;
    player.assistant_profile.statistics.counters.numen = 4;
    player.assistant_profile.statistics.counters.named_items = vec![AssistantNamedCount {
        name: "试炼石".into(),
        amount: 3,
    }];
    serde_json::from_str(&encode_player(&player).unwrap()).unwrap()
}

#[test]
fn assistant_statistics_survive_current_player_round_trip_without_runtime_state() {
    // Arrange
    let original = envelope();
    let encoded = serde_json::to_string(&original).unwrap();
    // Act
    let (loaded, migrated) = decode_player(&encoded).unwrap();
    // Assert
    assert!(!migrated);
    assert_eq!(loaded.assistant_profile.config_revision, 27);
    assert_eq!(
        loaded.assistant_profile.statistics.counters.running_ms,
        17_000
    );
    assert_eq!(loaded.assistant_profile.statistics.counters.experience, -31);
    assert_eq!(
        loaded.assistant_profile.statistics.counters.named_items[0].amount,
        3
    );
    let stored = serde_json::to_value(&loaded.assistant_profile.statistics).unwrap();
    assert_eq!(
        stored,
        original["player"]["assistant_profile"]["statistics"]
    );
    assert!(stored.get("phase").is_none());
    assert!(stored.get("baseline").is_none());
}

#[test]
fn assistant_statistics_missing_from_legacy_envelope_migrate_once_to_zero() {
    // Arrange: remove actual serialized field, do not pass a defaulted struct.
    let mut old = envelope();
    old["version"] = serde_json::json!(8);
    old["player"]["assistant_profile"]
        .as_object_mut()
        .unwrap()
        .remove("statistics");
    // Act
    let (loaded, migrated) = decode_player(&serde_json::to_string(&old).unwrap()).unwrap();
    // Assert
    assert!(migrated);
    assert_eq!(loaded.assistant_profile.config_revision, 27);
    assert_eq!(loaded.assistant_profile.statistics, Default::default());
    let (_, migrated_again) = decode_player(&encode_player(&loaded).unwrap()).unwrap();
    assert!(!migrated_again);
}

#[test]
fn assistant_statistics_missing_from_raw_legacy_save_migrate() {
    // Arrange
    let mut raw = envelope()["player"].clone();
    raw["assistant_profile"]
        .as_object_mut()
        .unwrap()
        .remove("statistics");
    // Act
    let (loaded, migrated) = decode_player(&serde_json::to_string(&raw).unwrap()).unwrap();
    // Assert
    assert!(migrated);
    assert_eq!(loaded.assistant_profile.statistics, Default::default());
}

#[test]
fn assistant_statistics_missing_from_current_envelope_are_not_legacy() {
    // Arrange
    let mut current = envelope();
    current["player"]["assistant_profile"]
        .as_object_mut()
        .unwrap()
        .remove("statistics");
    // Act
    let result = decode_player(&serde_json::to_string(&current).unwrap());
    // Assert
    assert!(result
        .unwrap_err()
        .to_string()
        .contains("missing assistant statistics"));
}

#[test]
fn assistant_statistics_explicit_invalid_record_fails_in_current_and_legacy_saves() {
    let valid = envelope()["player"]["assistant_profile"]["statistics"].clone();
    let mut unsupported = valid.clone();
    unsupported["schema_version"] = serde_json::json!(999);
    let mut fractional_callback = valid.clone();
    fractional_callback["counters"]["running_ms"] = serde_json::json!(1);
    let mut duplicate_names = valid.clone();
    duplicate_names["counters"]["named_items"] = serde_json::json!([
        {"name":"试炼石","amount":1}, {"name":"试炼石","amount":2}
    ]);
    let mut invalid_count = valid.clone();
    invalid_count["counters"]["kills"] = serde_json::json!(-1);
    let mut unknown_counter = valid.clone();
    unknown_counter["counters"]["statistics_baseline"] = serde_json::json!([1, 2]);
    for version in [0, 8, PLAYER_SAVE_VERSION] {
        for invalid in [
            serde_json::Value::Null,
            serde_json::json!({}),
            serde_json::json!({"schema_version":1}),
            unsupported.clone(),
            fractional_callback.clone(),
            duplicate_names.clone(),
            invalid_count.clone(),
            unknown_counter.clone(),
        ] {
            // Arrange
            let mut record = envelope();
            record["version"] = serde_json::json!(version);
            record["player"]["assistant_profile"]["statistics"] = invalid;
            if version == 0 {
                record = record["player"].clone();
            }
            // Act
            let result = decode_player(&serde_json::to_string(&record).unwrap());
            // Assert
            assert!(
                result.is_err(),
                "invalid explicit statistics accepted for version {version}"
            );
        }
    }
}

#[test]
fn assistant_statistics_writer_rejects_unsupported_version() {
    // Arrange
    let mut player = PlayerState {
        name: "错误统计".into(),
        ..Default::default()
    };
    player.assistant_profile.statistics.schema_version = 999;
    // Act
    let result = encode_player(&player);
    // Assert
    assert!(result
        .unwrap_err()
        .to_string()
        .contains("invalid assistant statistics"));
}
