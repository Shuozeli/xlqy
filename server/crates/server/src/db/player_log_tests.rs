//! Save envelope handling for `event_log`:
//! - v14+ omits `event_log` from the character JSON (it lives in standalone
//!   `event_log.sqlite3`).
//! - Legacy v10..=13 saves still decode `event_log` for one-time migration and
//!   fail closed if missing or using an unknown schema version.
#![cfg(test)]

use super::*;
use xlqy3_shared::player_log::{PlayerLogCategory, PlayerLogEntry};

fn saved_v14_player() -> serde_json::Value {
    let mut player = PlayerState {
        name: "日志保存".into(),
        ..Default::default()
    };
    player
        .event_log
        .push(PlayerLogEntry::kill("野猪", "杭州城", 40), 1_000);
    serde_json::from_str(&encode_player(&player).unwrap()).unwrap()
}

fn legacy_v13_saved_with_log() -> serde_json::Value {
    let mut value = saved_v14_player();
    value["version"] = serde_json::json!(13);
    let mut log = xlqy3_shared::player_log::PlayerEventLog::default();
    log.push(PlayerLogEntry::kill("野猪", "杭州城", 40), 1_000);
    log.push(PlayerLogEntry::upgrade("青铜剑", true, 1, 2, 300), 2_000);
    value["player"]["event_log"] = serde_json::to_value(&log).unwrap();
    value
}

#[test]
fn v14_player_save_omits_event_log_from_character_json() {
    let encoded_value = saved_v14_player();
    assert!(
        encoded_value["player"].get("event_log").is_none(),
        "v14 save must not serialize event_log into the character JSON blob"
    );
    let (loaded, migrated) =
        decode_player(&serde_json::to_string(&encoded_value).unwrap()).unwrap();
    assert!(!migrated);
    assert!(loaded.event_log.is_empty());
}

#[test]
fn legacy_v13_event_log_decodes_for_one_time_migration() {
    let encoded = serde_json::to_string(&legacy_v13_saved_with_log()).unwrap();
    let (loaded, migrated) = decode_player(&encoded).unwrap();
    assert!(migrated);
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
    let mut old = legacy_v13_saved_with_log();
    old["version"] = serde_json::json!(9);
    old["player"].as_object_mut().unwrap().remove("event_log");

    let (loaded, migrated) = decode_player(&serde_json::to_string(&old).unwrap()).unwrap();
    assert!(migrated);
    assert!(loaded.event_log.is_empty());
}

#[test]
fn legacy_v13_save_missing_event_log_still_fails_closed() {
    let mut legacy = legacy_v13_saved_with_log();
    legacy["player"]
        .as_object_mut()
        .unwrap()
        .remove("event_log");

    let result = decode_player(&serde_json::to_string(&legacy).unwrap());
    assert!(result
        .unwrap_err()
        .to_string()
        .contains("missing the player event log"));
}

#[test]
fn unknown_event_log_version_fails_the_player_load() {
    let mut future = legacy_v13_saved_with_log();
    future["player"]["event_log"]["schema_version"] = serde_json::json!(7);

    let result = decode_player(&serde_json::to_string(&future).unwrap());
    let error = format!("{:#}", result.unwrap_err());
    assert!(
        error.contains("unsupported player event log version 7"),
        "{error}"
    );
}
