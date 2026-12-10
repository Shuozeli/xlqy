//! Batch 4: 周活跃, 赛季 and 成就 rules against the production declarations.

use xlqy3_shared::models::{ItemSlot, PlayerState};
use xlqy3_shared::welfare::{WelfareResult, WelfareStatus};

use super::*;

/// The production goal rules (`GameData::goals` of a test world).
fn goal_rules() -> Option<&'static crate::goals::GoalRules> {
    Some(crate::goals::test_rules())
}

/// 2026-11-19, a Thursday inside 第一赛季 (2026-11-16 .. 2026-12-13).
const TODAY: i32 = 20_776;
/// 2026-11-16, the Monday the first season starts.
const SEASON_ONE_START: i32 = 20_773;

fn items() -> &'static ItemCatalogue {
    crate::pet_mount::test_items()
}

fn character() -> PlayerState {
    let mut player = PlayerState {
        name: "目标".into(),
        progress: xlqy3_shared::models::PlayerProgress {
            level: 60,
            ..Default::default()
        },
        ..PlayerState::default()
    };
    player.quests.task_state.source_day = TODAY;
    crate::rewards::roll(&mut player.welfare, TODAY);
    player
}

fn bag_count(player: &PlayerState, name: &str) -> u32 {
    player
        .inventory
        .bag
        .iter()
        .flatten()
        .filter(|item| item.name == name)
        .map(|item| u32::from(item.quantity))
        .sum()
}

fn wear(player: &mut PlayerState, slot: usize, item: ItemSlot) {
    player.inventory.equip[slot] = Some(item);
}

#[test]
fn season_constants_match_the_declaration() {
    // Arrange
    let rules = test_rules();

    // Act
    let season = rules.season_at(TODAY).unwrap();

    // Assert
    assert_eq!((season.id, season.start_day), (1, SEASON_ONE_START));
    assert_eq!(season.end_day, SEASON_ONE_START + 27);
    assert!(rules.season_at(SEASON_ONE_START - 1).is_none());
}

#[test]
fn activity_points_feed_week_and_season_one_to_one() {
    // Arrange
    let mut player = character();

    // Act
    crate::rewards::credit_tower_clear(&mut player, goal_rules(), TODAY);
    crate::rewards::credit_trial_clear(&mut player, goal_rules(), TODAY);

    // Assert
    assert_eq!(player.welfare.week_points, 20);
    assert_eq!(player.goals.season_id, 1);
    assert_eq!(player.goals.season_points, 20);
}

#[test]
fn capped_daily_points_do_not_count_for_the_week() {
    // Arrange
    let mut player = character();
    player.welfare.points = 95;

    // Act
    crate::rewards::credit_tower_clear(&mut player, goal_rules(), TODAY);

    // Assert
    assert_eq!(player.welfare.points, 100);
    assert_eq!(player.welfare.week_points, 5);
}

#[test]
fn week_points_reset_on_monday() {
    // Arrange
    let mut player = character();
    player.welfare.week_points = 450;
    player.welfare.week_chests_claimed = 1;
    let monday = crate::rewards::week_of(TODAY) + 7;

    // Act
    crate::rewards::roll(&mut player.welfare, monday);

    // Assert
    assert_eq!(player.welfare.week_points, 0);
    assert_eq!(player.welfare.week_chests_claimed, 0);
}

#[test]
fn week_points_survive_a_day_change_inside_the_week() {
    // Arrange
    let mut player = character();
    player.welfare.week_points = 120;

    // Act
    crate::rewards::roll(&mut player.welfare, TODAY + 1);

    // Assert
    assert_eq!(player.welfare.week_points, 120);
}

#[test]
fn weekly_chest_claims_once_through_the_ledger() {
    // Arrange
    let mut player = character();
    player.welfare.week_points = 320;

    // Act
    let first = claim_weekly(&mut player, items(), goal_rules(), 0, TODAY);
    let again = claim_weekly(&mut player, items(), goal_rules(), 0, TODAY);

    // Assert
    assert!(first.unwrap().contains("周活跃300点"));
    assert_eq!(again, Err(WelfareResult::AlreadyClaimed));
    assert_eq!(bag_count(&player, "强化宝石"), 2);
    let sources: Vec<_> = player
        .welfare
        .pending_grants
        .iter()
        .map(|grant| grant.source.as_str())
        .collect();
    assert_eq!(
        sources,
        [format!(
            "weekly_activity:week={} points=300",
            crate::rewards::week_of(TODAY)
        )
        .as_str()]
    );
}

#[test]
fn weekly_chest_below_its_threshold_is_refused() {
    // Arrange
    let mut player = character();
    player.welfare.week_points = 499;

    // Act
    let result = claim_weekly(&mut player, items(), goal_rules(), 1, TODAY);

    // Assert
    assert_eq!(result, Err(WelfareResult::NotReached));
    assert!(player.welfare.pending_grants.is_empty());
}

#[test]
fn season_level_ten_grants_an_upgrade_gem_set() {
    // Arrange
    let mut player = character();
    credit_season_points(&mut player, goal_rules(), 1_000, TODAY);

    // Act
    let result = claim_season(&mut player, items(), goal_rules(), 10, TODAY);

    // Assert
    assert!(result.is_ok());
    assert_eq!(bag_count(&player, "无瑕升级宝石"), 5);
    assert_eq!(bag_count(&player, "完美升级宝石"), 5);
    assert_eq!(player.goals.season_claimed, 1 << 9);
    assert_eq!(
        player.welfare.pending_grants[0].source,
        "season.level:season=1 level=10"
    );
}

#[test]
fn season_level_above_the_reached_level_is_refused() {
    // Arrange
    let mut player = character();
    credit_season_points(&mut player, goal_rules(), 999, TODAY);

    // Act
    let result = claim_season(&mut player, items(), goal_rules(), 10, TODAY);

    // Assert
    assert_eq!(result, Err(WelfareResult::NotReached));
}

#[test]
fn claim_all_takes_every_reached_unclaimed_level() {
    // Arrange
    let mut player = character();
    credit_season_points(&mut player, goal_rules(), 350, TODAY);
    claim_season(&mut player, items(), goal_rules(), 2, TODAY).unwrap();

    // Act
    let result = claim_season(&mut player, items(), goal_rules(), 0, TODAY);

    // Assert
    assert!(result.unwrap().contains("1级"));
    assert_eq!(player.goals.season_claimed, 0b111);
    assert_eq!(player.welfare.pending_grants.len(), 3);
}

#[test]
fn a_new_season_resets_points_and_unclaimed_levels_expire() {
    // Arrange
    let mut player = character();
    credit_season_points(&mut player, goal_rules(), 2_000, TODAY);
    let next_season = SEASON_ONE_START + 28;

    // Act
    let result = claim_season(&mut player, items(), goal_rules(), 10, next_season);

    // Assert
    assert_eq!(result, Err(WelfareResult::NotReached));
    assert_eq!((player.goals.season_id, player.goals.season_points), (2, 0));
}

#[test]
fn no_season_refuses_claims_and_earns_nothing() {
    // Arrange
    let mut player = character();
    let before = SEASON_ONE_START - 3;

    // Act
    credit_season_points(&mut player, goal_rules(), 500, before);
    let result = claim_season(&mut player, items(), goal_rules(), 1, before);

    // Assert
    assert_eq!(result, Err(WelfareResult::NoSeason));
    assert_eq!(player.goals.season_points, 0);
}

#[test]
fn tower_trial_and_commission_sources_add_season_points() {
    // Arrange
    let mut player = character();
    let sources = test_rules().sources;

    // Act
    credit_tower_first_clear(&mut player, goal_rules(), TODAY);
    credit_trial_clear(&mut player, goal_rules(), TODAY);
    crate::rewards::credit_commission(&mut player, goal_rules(), TODAY);

    // Assert
    assert_eq!(
        player.goals.season_points,
        sources.tower_first_clear
            + sources.trial_clear
            + sources.commission
            + u32::from(crate::rewards::COMMISSION_POINTS) * sources.activity_point
    );
}

#[test]
fn enhanced_worn_item_reaches_the_star_achievement() {
    // Arrange
    let mut player = character();
    wear(
        &mut player,
        0,
        ItemSlot {
            name: "测试头盔".into(),
            kind: 1,
            enchant: 13,
            ..ItemSlot::default()
        },
    );

    // Act
    let reached = evaluate(&mut player, items(), goal_rules(), TODAY);

    // Assert
    assert!(reached.contains(&"初露锋芒".to_owned()));
    assert!(reached.contains(&"强化名匠".to_owned()));
    assert!(player.goals.achievement("enhance_16").is_none());
    assert_eq!(
        player.goals.achievement("enhance_13").unwrap().achieved_day,
        TODAY
    );
}

#[test]
fn achievement_claim_grants_rewards_and_title_once() {
    // Arrange
    let mut player = character();
    player.tower.all_time_best_floor = 30;

    // Act
    let first = claim_achievement(&mut player, items(), goal_rules(), "tower_30", TODAY);
    let again = claim_achievement(&mut player, items(), goal_rules(), "tower_30", TODAY);

    // Assert
    assert!(first.unwrap().contains("登塔三十层"));
    assert_eq!(again, Err(WelfareResult::AlreadyClaimed));
    assert_eq!(bag_count(&player, "70级神器碎片"), 2);
    assert!(player
        .welfare
        .pending_grants
        .iter()
        .any(|grant| grant.source == "achievement:tower_30"));
}

#[test]
fn unreached_and_unknown_achievements_are_refused() {
    // Arrange
    let mut player = character();

    // Act
    let unreached = claim_achievement(&mut player, items(), goal_rules(), "ascension_5", TODAY);
    let unknown = claim_achievement(&mut player, items(), goal_rules(), "no_such", TODAY);

    // Assert
    assert_eq!(unreached, Err(WelfareResult::NotReached));
    assert_eq!(unknown, Err(WelfareResult::UnknownKey));
}

#[test]
fn ghost_king_kill_counts_for_its_achievement() {
    // Arrange
    let mut player = character();

    // Act
    crate::rewards::credit_kill(&mut player, goal_rules(), GHOST_KING, TODAY, true);
    let reached = evaluate(&mut player, items(), goal_rules(), TODAY);

    // Assert
    assert_eq!(player.goals.ghost_king_kills, 1);
    assert!(reached.contains(&"斩鬼英雄".to_owned()));
}

#[test]
fn cycle_tasks_accumulate_across_days() {
    // Arrange
    let mut player = character();
    player.goals.cycle_total = 97;
    crate::task_state::set_source_value(&mut player, "Day", "循环活动", 4).unwrap();

    // Act
    crate::rewards::reconcile_cycle(&mut player, goal_rules(), TODAY);

    // Assert
    assert_eq!(player.goals.cycle_total, 101);
    assert_eq!(progress(&player, items(), ConditionKind::CycleTasks), 101);
}

#[test]
fn maze_completion_counts_once_a_day() {
    // Arrange
    let mut player = character();
    crate::task_state::set_source_value(&mut player, "Day", "黄鹤楼地宫", 1).unwrap();

    // Act
    let first = reconcile_maze(&mut player, TODAY);
    let second = reconcile_maze(&mut player, TODAY);

    // Assert
    assert!(first && !second);
    assert_eq!(player.goals.maze_clears, 1);
}

#[test]
fn gold_refine_line_counts_on_worn_items() {
    // Arrange
    use xlqy3_shared::equipment_progression::{RefineLine, RefineStat, RefineTier};
    let mut player = character();
    let mut item = ItemSlot {
        name: "测试武器".into(),
        kind: 1,
        ..ItemSlot::default()
    };
    item.refine_lines.push(RefineLine {
        stat: RefineStat::ALL[0],
        tier: RefineTier::Gold,
        value: 1,
    });
    wear(&mut player, 1, item);

    // Act
    let value = progress(&player, items(), ConditionKind::RefineGoldLine);

    // Assert
    assert_eq!(value, 1);
}

#[test]
fn status_reports_week_season_and_achievements() {
    // Arrange
    let mut player = character();
    player.welfare.week_points = 520;
    player.welfare.week_chests_claimed = 1;
    credit_season_points(&mut player, goal_rules(), 1_050, TODAY);
    let mut status = WelfareStatus::default();

    // Act
    fill_status(&mut status, &player, items(), goal_rules(), TODAY);

    // Assert
    let chests: Vec<_> = status
        .weekly_chests
        .iter()
        .map(|chest| (chest.points_required, chest.claimed, chest.claimable))
        .collect();
    assert_eq!(
        chests,
        [(300, true, false), (500, false, true), (700, false, false)]
    );
    assert!(status.season_active);
    assert_eq!((status.season_level, status.season_level_max), (10, 50));
    assert_eq!(status.season_levels.len(), 50);
    assert!(status.season_levels[9].major && status.season_levels[9].claimable);
    assert!(!status.season_levels[10].claimable);
    assert_eq!(status.achievements.len(), test_rules().achievements.len());
}
