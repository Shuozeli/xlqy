#![cfg(test)]

use super::*;
use crate::encode::{decode_c2s, encode_c2s, is_world_snapshot_frame};
use crate::models::{C2sMsg, PlayerState};

fn commission(progress: u16, completed: bool) -> Commission {
    Commission {
        id: "kill-1".into(),
        kind: CommissionKind::Kill,
        target: "猛鳄".into(),
        map: "洞庭湖".into(),
        required: 20,
        progress,
        accepted: true,
        completed,
        revision: 0,
    }
}

fn activity(progress: u32, completed: bool) -> ActivityTask {
    ActivityTask {
        id: "daily/tower".into(),
        period: 20_000,
        required: 1,
        progress,
        completed,
        revision: 4,
    }
}

#[test]
fn version_one_state_migrates_to_the_current_version_and_keeps_commissions() {
    // Arrange
    let mut state = AfkState {
        schema_version: SCHEMA_VERSION_V1,
        commissions: vec![commission(3, false)],
        ..AfkState::default()
    };

    // Act
    let migrated = state.migrate();

    // Assert
    assert!(migrated);
    assert_eq!(state.schema_version, SCHEMA_VERSION);
    assert_eq!(state.commissions, vec![commission(3, false)]);
    assert!(state.activities.is_empty());
    assert!(state.validate().is_ok());
}

#[test]
fn version_one_save_json_without_activities_decodes() {
    // Arrange
    let mut value = serde_json::to_value(AfkState::default()).unwrap();
    let object = value.as_object_mut().unwrap();
    object.remove("activities");
    object.insert("schema_version".into(), 1.into());
    object.insert(
        "quest".into(),
        serde_json::json!({"cycle": true, "side": true, "commissions": true}),
    );

    // Act
    let mut state: AfkState = serde_json::from_value(value).unwrap();
    let migrated = state.migrate();

    // Assert
    assert!(migrated && state.validate().is_ok());
}

#[test]
fn completed_activity_below_its_requirement_fails_validation() {
    // Arrange
    let state = AfkState {
        activities: vec![activity(0, true)],
        ..AfkState::default()
    };

    // Act
    let result = state.validate();

    // Assert
    assert!(result.is_err());
}

#[test]
fn duplicate_activity_ids_fail_validation() {
    // Arrange
    let state = AfkState {
        activities: vec![activity(0, false), activity(1, true)],
        ..AfkState::default()
    };

    // Act
    let result = state.validate();

    // Assert
    assert!(result.is_err());
}

#[test]
fn default_state_validates_at_the_current_schema() {
    // Arrange
    let state = AfkState::default();

    // Act
    let result = state.validate();

    // Assert
    assert!(result.is_ok());
    assert_eq!(state.schema_version, SCHEMA_VERSION);
}

#[test]
fn unknown_schema_version_fails_validation() {
    // Arrange
    let state = AfkState {
        schema_version: 4,
        ..AfkState::default()
    };

    // Act
    let result = state.validate();

    // Assert
    assert!(result.is_err());
}

#[test]
fn commission_progress_beyond_the_requirement_fails_validation() {
    // Arrange
    let state = AfkState {
        commissions: vec![commission(21, false)],
        ..AfkState::default()
    };

    // Act
    let result = state.validate();

    // Assert
    assert!(result.is_err());
}

#[test]
fn completed_commission_below_its_requirement_fails_validation() {
    // Arrange
    let state = AfkState {
        commissions: vec![commission(19, true)],
        ..AfkState::default()
    };

    // Act
    let result = state.validate();

    // Assert
    assert!(result.is_err());
}

#[test]
fn pending_offline_settlement_without_a_rate_fails_validation() {
    // Arrange
    let mut state = AfkState::default();
    state.offline.since_unix_ms = 1_000;

    // Act
    let result = state.validate();

    // Assert
    assert!(result.is_err());
}

#[test]
fn unordered_rate_samples_fail_validation() {
    // Arrange
    let mut state = AfkState::default();
    state.offline.samples = vec![
        RateSample {
            day: 5,
            ..RateSample::default()
        },
        RateSample {
            day: 4,
            ..RateSample::default()
        },
    ];

    // Act
    let result = state.validate();

    // Assert
    assert!(result.is_err());
}

#[test]
fn player_save_round_trips_the_afk_state() {
    // Arrange
    let mut player = PlayerState::default();
    player.afk.commission_day = 20_400;
    player.afk.commissions = vec![commission(7, false)];
    player.afk.offline.enabled = true;
    player.afk.offline.since_unix_ms = 99;
    player.afk.offline.rate = Some(HourlyRate {
        numen: 30,
        gold: 5_000,
        items: vec![("强化宝石".into(), 500)],
        sample_days: 3,
    });
    player.manage_time_seconds = 7_200;

    // Act
    let json = serde_json::to_string(&player).expect("encode player");
    let decoded: PlayerState = serde_json::from_str(&json).expect("decode player");

    // Assert
    assert_eq!(decoded.afk, player.afk);
    assert_eq!(decoded.manage_time_seconds, 7_200);
}

#[test]
fn save_without_an_afk_record_decodes_the_default_state() {
    // Arrange
    let mut value = serde_json::to_value(PlayerState::default()).expect("encode player");
    value.as_object_mut().expect("player object").remove("afk");

    // Act
    let decoded: PlayerState = serde_json::from_value(value).expect("decode legacy player");

    // Assert
    assert_eq!(decoded.afk, AfkState::default());
}

#[test]
fn afk_request_round_trips_through_the_c2s_wrapper() {
    // Arrange
    let message = C2sMsg::AfkRequest {
        request: AfkRequest {
            action: AfkAction::SellMaterial,
            offline_enabled: true,
            index: 5,
            option: 1,
            revision: 77,
        },
    };

    // Act
    let decoded = decode_c2s(&encode_c2s(&message)).expect("decode afk request");

    // Assert
    assert_eq!(format!("{decoded:?}"), format!("{message:?}"));
}

fn daily_view() -> DailyTasksView {
    let sources = vec![MaterialSourceView {
        map: "杭州城".into(),
        from: vec!["一级矿藏".into()],
    }];
    DailyTasksView {
        revision: 9,
        tasks: vec![
            DailyTaskView {
                kind: DailyKind::Kill,
                target: "野狗".into(),
                map: "仙霞岭".into(),
                required: 30,
                chosen: true,
                progress: 4,
                ..DailyTaskView::default()
            },
            DailyTaskView {
                kind: DailyKind::Deliver,
                target: "铁矿石".into(),
                map: "杭州城".into(),
                required: 10,
                skill: "挖矿".into(),
                sources: sources.clone(),
                ..DailyTaskView::default()
            },
        ],
        picks: 3,
        reward: "元神×80".into(),
        points: 35,
        kill_picks: 1,
        deliver_picks: 2,
        kill_choices: vec!["强化宝石×1".into()],
        deliver_choices: vec!["兽魂石×2".into()],
        purchases_left: 5,
        purchases: vec![PurchaseView {
            material: "兔毛".into(),
            skill: "剥取".into(),
            rank: 0,
            count: 10,
            sources,
            reward: "仙币×5000".into(),
            pet_reward: "灵泉露×1".into(),
        }],
    }
}

#[test]
fn english_sessions_get_reward_texts_but_keep_names_that_match_the_bag() {
    // Arrange
    let status = AfkStatus {
        daily: Some(daily_view()),
        ..AfkStatus::default()
    };
    let frame = codec::status_frame(&status);

    // Act
    let localized = crate::i18n::outbound::localize_frame(crate::i18n::Locale::En, frame);

    // Assert
    let daily = codec::decode_status_frame(&localized).and_then(|s| s.daily).expect("daily");
    assert_eq!(daily.tasks[1].target, "铁矿石");
    assert_eq!(daily.purchases[0].material, "兔毛");
    assert_eq!(daily.tasks[0].map, "仙霞岭");
    for text in [&daily.reward, &daily.kill_choices[0], &daily.purchases[0].reward] {
        assert!(!crate::i18n::text::contains_cjk(text), "{text}");
    }
}

#[test]
fn status_frame_round_trips_every_field() {
    // Arrange
    let status = AfkStatus {
        result: AfkResult::Ok,
        message: "已开启离线挂机".into(),
        cycle_done_today: 3,
        cycle_max: 10,
        commission_day: 20_400,
        commissions: vec![CommissionView {
            kind: CommissionKind::Gather,
            target: "一级药草".into(),
            map: "天目山".into(),
            required: 10,
            progress: 2,
            accepted: true,
            completed: false,
            reward: "元神×30".into(),
        }],
        offline_enabled: true,
        offline_rate: HourlyRate {
            numen: 40,
            gold: 9_000,
            items: vec![("铁矿石".into(), 2_500)],
            sample_days: 5,
        },
        offline_free_left_secs: 3_600,
        offline_extra_available_secs: 7_200,
        offline_percent: 70,
        last_report: Some(OfflineReport {
            at_unix_ms: 123,
            offline_secs: 40_000,
            settled_secs: 30_000,
            free_secs: 28_800,
            extra_secs: 1_200,
            numen: 233,
            gold: 52_500,
            items: vec![("铁矿石".into(), 14)],
        }),
        daily: Some(daily_view()),
    };

    // Act
    let frame = codec::status_frame(&status);
    let decoded = codec::decode_status_frame(&frame).expect("decode afk status");

    // Assert
    assert_eq!(decoded, status);
    assert!(is_world_snapshot_frame(&frame), "S2cMsg consumers skip the afk frame");
}

#[test]
fn version_two_record_with_quest_settings_decodes_without_them() {
    // Arrange: afk schema 2 still carried the removed 任务挂机 settings.
    let json = r#"{"schema_version":2,"quest":{"cycle":true,"side":true,"commissions":false},
        "commission_day":7,"commissions":[],"offline":{"enabled":true,"samples":[],
        "since_unix_ms":0,"rate":null,"used_day":0,"used_free_secs":0,"used_extra_secs":0,
        "last_report":null},"activities":[]}"#;

    // Act
    let mut state: AfkState = serde_json::from_str(json).expect("decode schema 2");
    let migrated = state.migrate();

    // Assert
    assert!(migrated);
    assert_eq!(state.schema_version, SCHEMA_VERSION);
    assert!(state.validate().is_ok());
    assert_eq!(state.commission_day, 7);
    assert!(state.offline.enabled);
    let saved = serde_json::to_value(&state).expect("encode");
    assert!(saved.get("quest").is_none());
}

#[test]
fn current_record_carrying_quest_settings_fails_to_decode() {
    // Arrange
    let mut value = serde_json::to_value(AfkState::default()).expect("encode");
    value["quest"] = serde_json::json!({"cycle": true, "side": true, "commissions": true});

    // Act
    let result = serde_json::from_value::<AfkState>(value);

    // Assert
    assert!(result.is_err());
}

#[test]
fn current_record_with_an_unknown_field_fails_to_decode() {
    // Arrange
    let mut value = serde_json::to_value(AfkState::default()).expect("encode");
    value["runs"] = serde_json::json!([]);

    // Act
    let result = serde_json::from_value::<AfkState>(value);

    // Assert
    assert!(result.is_err());
}
