use super::*;
use xlqy_core::welfare::{
    WelfareAchievement, WelfareChest, WelfareSeasonLevel, WelfareStatus, WelfareWeeklyChest,
};

#[test]
fn november_2026_starts_on_a_sunday() {
    // Arrange
    let month = 202_611;

    // Act
    let weekday = first_weekday(month);

    // Assert: 0 = 周一 … 6 = 周日.
    assert_eq!(weekday, 6);
}

#[test]
fn projection_flattens_chests_and_the_calendar() {
    // Arrange
    let state = WelfareState {
        status: Some(WelfareStatus {
            sign_month: 202_611,
            sign_month_days: 30,
            sign_mask: 0b101,
            sign_today: 3,
            signed_today: true,
            chests: vec![
                WelfareChest {
                    points_required: 20,
                    claimed: true,
                    ..WelfareChest::default()
                },
                WelfareChest {
                    tier: 1,
                    points_required: 40,
                    claimable: true,
                    ..WelfareChest::default()
                },
            ],
            ..WelfareStatus::default()
        }),
        pending: false,
    };

    // Act
    let view = project_welfare(&state);

    // Assert
    assert!(view.loaded);
    assert_eq!(view.chest_points, [20, 40]);
    assert_eq!(view.chest_states, [CHEST_CLAIMED, CHEST_CLAIMABLE]);
    assert_eq!((view.month_days, view.first_weekday), (30, 6));
    assert_eq!(view.sign_mask, 0b101);
}

#[test]
fn projection_flattens_weekly_season_and_achievements() {
    // Arrange
    let state = WelfareState {
        status: Some(WelfareStatus {
            week_points: 520,
            weekly_chests: vec![
                WelfareWeeklyChest {
                    points_required: 300,
                    claimed: true,
                    ..WelfareWeeklyChest::default()
                },
                WelfareWeeklyChest {
                    tier: 1,
                    points_required: 500,
                    claimable: true,
                    ..WelfareWeeklyChest::default()
                },
                WelfareWeeklyChest {
                    tier: 2,
                    points_required: 700,
                    ..WelfareWeeklyChest::default()
                },
            ],
            season_active: true,
            season_name: "第一赛季".to_owned(),
            season_start_day: 20_773,
            season_end_day: 20_800,
            season_level: 10,
            season_level_max: 50,
            season_levels: vec![WelfareSeasonLevel {
                level: 10,
                points_required: 1_000,
                claimable: true,
                major: true,
                ..WelfareSeasonLevel::default()
            }],
            achievements: vec![
                WelfareAchievement {
                    id: "a".to_owned(),
                    achieved: true,
                    ..WelfareAchievement::default()
                },
                WelfareAchievement {
                    id: "b".to_owned(),
                    progress: 3,
                    target: 5,
                    ..WelfareAchievement::default()
                },
            ],
            ..WelfareStatus::default()
        }),
        pending: false,
    };

    // Act
    let view = project_welfare(&state);

    // Assert
    assert_eq!(view.week_points, 520);
    assert_eq!(view.weekly_points, [300, 500, 700]);
    assert_eq!(
        view.weekly_states,
        [CHEST_CLAIMED, CHEST_CLAIMABLE, CHEST_LOCKED]
    );
    assert!(view.season_active);
    assert_eq!(
        (view.season_start_day, view.season_end_day),
        (20_773, 20_800)
    );
    assert_eq!((view.season_level, view.season_level_max), (10, 50));
    assert_eq!(view.season_level_numbers, [10]);
    assert_eq!(view.season_level_states, [CHEST_CLAIMABLE]);
    assert_eq!(view.season_level_major, [1]);
    assert_eq!(view.achievement_ids, ["a", "b"]);
    assert_eq!(view.achievement_states, [CHEST_CLAIMABLE, CHEST_LOCKED]);
    assert_eq!(view.achievement_progress, [0, 3]);
}
