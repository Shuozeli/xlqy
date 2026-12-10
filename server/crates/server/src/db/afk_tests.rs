//! 挂机 batch 3 state is versioned durable storage inside the player save.
#![cfg(test)]

use super::*;
use xlqy3_shared::afk::{Commission, CommissionKind, HourlyRate, RateSample};

fn player_with_afk() -> PlayerState {
    let mut player = PlayerState {
        name: "挂机保存".into(),
        clocks: xlqy3_shared::models::PlayerClocks {
            manage_time_seconds: 5_400,
            ..Default::default()
        },
        ..Default::default()
    };
    player.afk.commission_day = 20_400;
    player.afk.commissions = vec![Commission {
        id: "kill/巫山/黑熊".into(),
        kind: CommissionKind::Kill,
        target: "黑熊".into(),
        map: "巫山".into(),
        required: 50,
        progress: 12,
        accepted: true,
        completed: false,
        revision: 0,
    }];
    player.afk.offline.enabled = true;
    player.afk.offline.samples = vec![RateSample {
        day: 20_399,
        run_secs: 3_600,
        numen: 120,
        gold: 40_000,
        items: vec![("强化宝石".into(), 2)],
    }];
    player.afk.offline.since_unix_ms = 1_000;
    player.afk.offline.rate = Some(HourlyRate {
        numen: 120,
        gold: 40_000,
        items: vec![("强化宝石".into(), 2_000)],
        sample_days: 1,
    });
    player
}

#[test]
fn afk_state_and_manage_time_survive_a_player_save_round_trip() {
    // Arrange
    let player = player_with_afk();
    let encoded = encode_player(&player).unwrap();

    // Act
    let (loaded, migrated) = decode_player(&encoded).unwrap();

    // Assert
    assert!(!migrated);
    assert_eq!(loaded.afk, player.afk);
    assert_eq!(loaded.clocks.manage_time_seconds, 5_400);
}

#[test]
fn unknown_afk_schema_version_fails_closed() {
    // Arrange
    let mut value: serde_json::Value =
        serde_json::from_str(&encode_player(&player_with_afk()).unwrap()).unwrap();
    value["player"]["afk"]["schema_version"] = serde_json::json!(9);

    // Act
    let result = decode_player(&value.to_string());

    // Assert
    assert!(result.is_err());
}

#[test]
fn out_of_range_commission_progress_fails_closed() {
    // Arrange
    let mut value: serde_json::Value =
        serde_json::from_str(&encode_player(&player_with_afk()).unwrap()).unwrap();
    value["player"]["afk"]["commissions"][0]["progress"] = serde_json::json!(99);

    // Act
    let result = decode_player(&value.to_string());

    // Assert
    assert!(result.is_err());
}

#[test]
fn version_one_afk_save_migrates_accepted_commissions_into_activity_tasks() {
    // Arrange: a save written before 活动任务 (afk schema 1, no
    // `activities`, no per-commission revision).
    let mut value: serde_json::Value =
        serde_json::from_str(&encode_player(&player_with_afk()).unwrap()).unwrap();
    let afk = value["player"]["afk"].as_object_mut().unwrap();
    afk.insert("schema_version".into(), serde_json::json!(1));
    afk.insert(
        "quest".into(),
        serde_json::json!({"cycle": true, "side": true, "commissions": true}),
    );
    afk.remove("activities");
    afk.get_mut("commissions").unwrap()[0]
        .as_object_mut()
        .unwrap()
        .remove("revision");

    // Act
    let (loaded, migrated) = decode_player(&value.to_string()).unwrap();

    // Assert
    assert!(migrated);
    assert_eq!(loaded.afk.schema_version, xlqy3_shared::afk::SCHEMA_VERSION);
    assert_eq!(loaded.afk.commissions, player_with_afk().afk.commissions);
    let (records, objectives) =
        crate::afk::activity::snapshot_rows(&loaded, Some(crate::afk::activity::test_display()));
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].id, "activity:commission/kill/巫山/黑熊");
    assert!(records[0].activity);
    assert_eq!((objectives[0].progress, objectives[0].required), (12, 50));
}

/// A save written while 任务挂机 existed (afk schema 2): its task-group
/// settings sit beside the 每日委托 and 离线挂机 state.
fn version_two_save_with_quest_settings() -> serde_json::Value {
    let mut value: serde_json::Value =
        serde_json::from_str(&encode_player(&player_with_afk()).unwrap()).unwrap();
    let afk = value["player"]["afk"].as_object_mut().unwrap();
    afk.insert("schema_version".into(), serde_json::json!(2));
    afk.insert(
        "quest".into(),
        serde_json::json!({"cycle": true, "side": false, "commissions": true}),
    );
    value
}

#[test]
fn version_two_afk_save_drops_the_removed_quest_loop_settings() {
    // Arrange: 任务挂机 was removed on 2026-11-23 (afk schema 3).
    let value = version_two_save_with_quest_settings();

    // Act
    let (loaded, migrated) = decode_player(&value.to_string()).unwrap();

    // Assert: the quest settings are gone, everything else is kept, and the
    // next save is written without them.
    assert!(migrated);
    assert_eq!(loaded.afk.schema_version, xlqy3_shared::afk::SCHEMA_VERSION);
    assert_eq!(xlqy3_shared::afk::SCHEMA_VERSION, 3);
    assert_eq!(loaded.afk, player_with_afk().afk);
    let saved: serde_json::Value = serde_json::from_str(&encode_player(&loaded).unwrap()).unwrap();
    assert!(saved["player"]["afk"].get("quest").is_none());
    assert_eq!(
        saved["player"]["afk"]["schema_version"],
        serde_json::json!(3)
    );
}

#[test]
fn version_three_afk_save_with_quest_settings_fails_closed() {
    // Arrange: schema 3 has no 任务挂机 settings, so a record carrying them
    // is not a schema-3 record.
    let mut value = version_two_save_with_quest_settings();
    value["player"]["afk"]["schema_version"] = serde_json::json!(3);

    // Act
    let result = decode_player(&value.to_string());

    // Assert
    assert!(result.is_err());
}

#[test]
fn malformed_legacy_quest_settings_fail_closed() {
    // Arrange
    let mut value = version_two_save_with_quest_settings();
    value["player"]["afk"]["quest"]["running"] = serde_json::json!(true);

    // Act
    let result = decode_player(&value.to_string());

    // Assert
    assert!(result.is_err());
}
