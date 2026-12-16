use super::*;
use crate::encode::{decode_c2s, encode_c2s, is_world_snapshot_frame};
use crate::models::C2sMsg;

#[test]
fn capped_experience_converts_whole_numen_and_keeps_the_remainder() {
    // Arrange
    let mut state = WelfareState::default();

    // Act
    let first = state.convert_capped_exp(150_000);
    let second = state.convert_capped_exp(60_000);

    // Assert
    assert_eq!((first, second), (1, 1));
    assert_eq!(state.cap_exp_remainder, 10_000);
    assert_eq!(state.cap_numen_unledgered, 2);
}

#[test]
fn non_positive_experience_never_converts() {
    // Arrange
    let mut state = WelfareState::default();

    // Act
    let minted = state.convert_capped_exp(-5) + state.convert_capped_exp(0);

    // Assert
    assert_eq!(minted, 0);
    assert_eq!(state, WelfareState::default());
}

#[test]
fn unknown_schema_version_fails_validation() {
    // Arrange
    let state = WelfareState {
        schema_version: 2,
        ..WelfareState::default()
    };

    // Act
    let result = state.validate();

    // Assert
    assert!(result.is_err());
}

#[test]
fn welfare_request_round_trips_through_the_c2s_wrapper() {
    // Arrange
    let message = C2sMsg::WelfareRequest {
        action: WelfareAction::ClaimChest,
        tier: 3,
        key: String::new(),
    };

    // Act
    let decoded = decode_c2s(&encode_c2s(&message)).expect("decode welfare request");

    // Assert
    assert_eq!(format!("{decoded:?}"), format!("{message:?}"));
}

#[test]
fn status_frame_round_trips_and_is_skipped_by_legacy_consumers() {
    // Arrange
    let status = WelfareStatus {
        result: WelfareResult::Claimed,
        message: "获得 强化宝石×1".into(),
        day: 20_776,
        points: 45,
        points_cap: 100,
        sources: vec![PointSource {
            label: "循环任务".into(),
            points: 25,
            max_points: 50,
        }],
        chests: vec![ChestStatus {
            tier: 1,
            points_required: 40,
            claimed: true,
            claimable: false,
            contents: "强化宝石×1".into(),
        }],
        account_claimers: 1,
        account_claimers_max: 2,
        account_slot_held: true,
        sign_month: 202_611,
        sign_month_days: 30,
        sign_mask: 0b101,
        signed_today: true,
        sign_today: 19,
        sign_daily_contents: "仙币×10000".into(),
        sign_milestones: vec![SignMilestoneStatus {
            days: 7,
            reached: false,
            contents: "元宝×30".into(),
        }],
        week_item_gold: 20,
        week_item_gold_cap: 500,
        exp_to_numen_remainder: 12_345,
        exp_per_numen: EXP_PER_NUMEN,
        at_level_cap: true,
        week_points: 340,
        weekly_chests: vec![WeeklyChestStatus {
            tier: 0,
            points_required: 300,
            claimed: false,
            claimable: true,
            contents: "元宝×30".into(),
        }],
        season_active: true,
        season_id: 1,
        season_name: "第一赛季".into(),
        season_start_day: 20_773,
        season_end_day: 20_800,
        season_points: 1_234,
        season_level: 12,
        season_level_max: 50,
        season_points_per_level: 100,
        season_levels: vec![SeasonLevelStatus {
            level: 10,
            points_required: 1_000,
            claimed: false,
            claimable: true,
            major: true,
            contents: "升级宝石×1".into(),
        }],
        achievements: vec![AchievementStatus {
            id: "enhance_10".into(),
            name: "强化十星".into(),
            category: "强化".into(),
            description: "任意一件装备强化到10星".into(),
            progress: 7,
            target: 10,
            achieved: false,
            claimed: false,
            contents: "元宝×20".into(),
        }],
        tower_top_floor: 30,
        trials: vec![TrialInfoStatus {
            id: "wind_terrace".into(),
            name: "御风台".into(),
            top_grade_contents: "坐骑灵羽×4".into(),
            floor_choices: vec![12, 9, 2],
            best_floor: 13,
        }],
        calendar: vec![CalendarEventStatus {
            name: "七星洞二层".into(),
            place: "七星洞二层".into(),
            weekday: 0,
            start_minute: 0,
            end_minute: 1440,
            all_day: true,
        }],
        calendar_weekday: 7,
        calendar_minute: 615,
    };

    // Act
    let frame = codec::status_frame(&status);

    // Assert
    assert_eq!(codec::decode_status_frame(&frame), Some(status));
    assert!(is_world_snapshot_frame(&frame));
}

#[test]
fn batch_four_achievement_claim_round_trips_its_key() {
    // Arrange
    let message = C2sMsg::WelfareRequest {
        action: WelfareAction::ClaimAchievement,
        tier: 0,
        key: "tower_30".into(),
    };

    // Act
    let decoded = decode_c2s(&encode_c2s(&message)).expect("decode welfare request");

    // Assert
    assert_eq!(format!("{decoded:?}"), format!("{message:?}"));
}

#[test]
fn ambassador_shortcut_request_round_trips_its_page() {
    // Arrange
    let message = C2sMsg::WelfareRequest {
        action: WelfareAction::OpenAmbassador,
        tier: 0,
        key: "welfare".into(),
    };

    // Act
    let decoded = decode_c2s(&encode_c2s(&message)).expect("decode welfare request");

    // Assert
    assert_eq!(format!("{decoded:?}"), format!("{message:?}"));
}

#[test]
fn batch_four_actions_and_results_have_stable_wire_values() {
    // Arrange
    let actions = [3u8, 4, 5, 6, 7];

    // Act
    let decoded: Vec<_> = actions.iter().map(|v| WelfareAction::from_u8(*v)).collect();

    // Assert
    assert_eq!(
        decoded,
        [
            Some(WelfareAction::ClaimWeekly),
            Some(WelfareAction::ClaimSeason),
            Some(WelfareAction::ClaimAchievement),
            Some(WelfareAction::OpenAmbassador),
            None
        ]
    );
    assert_eq!(WelfareResult::from_u8(11), WelfareResult::UnknownKey);
}
