#![cfg(test)]

use std::collections::BTreeMap;

use rand::SeedableRng;
use xlqy3_shared::afk::{Commission, CommissionKind, HourlyRate, RateSample};
use xlqy3_shared::models::{AscClass, PlayerState};

use super::daily::Context;
use super::daily_declaration::{production_for_tests, DailyCatalogue};
use super::{commissions, offline};

const DAY: i32 = 20_400;

fn catalogue() -> &'static DailyCatalogue {
    static CATALOGUE: std::sync::OnceLock<DailyCatalogue> = std::sync::OnceLock::new();
    CATALOGUE.get_or_init(|| production_for_tests(crate::pet_mount::test_items()))
}

fn context(today: i32) -> Context<'static> {
    Context {
        catalogue: catalogue(),
        items: crate::pet_mount::test_items(),
        goals: Some(crate::goals::test_rules()),
        today,
    }
}

fn player(asc: AscClass) -> PlayerState {
    PlayerState {
        name: "委托测试".into(),
        level: 120,
        asc_class: asc,
        ..PlayerState::default()
    }
}

// ── 更新当天的旧每日委托 ─────────────────────────────────────────────────────

/// A save of the update day: one accepted and one open old commission.
fn legacy_player() -> PlayerState {
    let commission = |target: &str, accepted: bool| Commission {
        id: format!("kill/巫山/{target}"),
        kind: CommissionKind::Kill,
        target: target.into(),
        map: "巫山".into(),
        required: 2,
        progress: 0,
        accepted,
        completed: false,
        revision: 0,
    };
    let mut player = player(AscClass::Fourth);
    player.afk.commission_day = DAY;
    player.afk.commissions = vec![commission("黑熊", true), commission("白熊", false)];
    player
}

fn roll(player: &mut PlayerState, today: i32) -> bool {
    let mut rng = rand::rngs::StdRng::seed_from_u64(7);
    commissions::roll(player, catalogue(), today, &mut rng)
}

#[test]
fn old_commissions_stay_for_the_update_day_and_start_by_themselves() {
    // Arrange
    let mut player = legacy_player();

    // Act
    let changed = roll(&mut player, DAY);

    // Assert
    assert!(changed);
    assert!(player.afk.commissions.iter().all(|commission| commission.accepted));
    assert!(player.afk.daily.tasks.is_empty(), "no new tasks on that day");
}

#[test]
fn the_next_day_replaces_old_commissions_with_the_new_tasks() {
    // Arrange
    let mut player = legacy_player();

    // Act
    roll(&mut player, DAY + 1);

    // Assert
    assert!(player.afk.commissions.is_empty());
    assert_eq!(player.afk.daily.day, DAY + 1);
    assert_eq!(player.afk.daily.tasks.len(), 5);
}

#[test]
fn an_old_commission_still_pays_its_old_reward_once() {
    // Arrange
    let mut player = legacy_player();
    let numen_before = player.numen;

    // Act
    let mut completed = Vec::new();
    for _ in 0..3 {
        completed.extend(commissions::record_kill(&mut player, &context(DAY), "黑熊", "巫山"));
    }

    // Assert
    assert_eq!(completed.len(), 1);
    assert!(player.afk.commissions[0].completed);
    assert_eq!(player.numen, numen_before + 100);
    assert_eq!(player.welfare.commission_points, crate::rewards::COMMISSION_POINTS);
    assert!(player
        .welfare
        .pending_grants
        .iter()
        .any(|grant| grant.source == format!("{}:kill/巫山/黑熊", commissions::LEDGER_KIND)));
    assert!(player.afk.validate().is_ok());
}

#[test]
fn old_commissions_count_only_accepted_kills_of_their_base_map() {
    // Arrange
    let mut player = legacy_player();
    let instance = xlqy3_shared::map_key::instance_key("巫山", "tower", "1");

    // Act
    for (name, map) in [("白熊", "巫山"), ("黑熊", "别的地图"), ("黑熊", instance.as_str())] {
        commissions::record_kill(&mut player, &context(DAY), name, map);
    }

    // Assert
    let progress: Vec<u16> = player.afk.commissions.iter().map(|c| c.progress).collect();
    assert_eq!(progress, [1, 0]);
}

// ── 离线挂机 ─────────────────────────────────────────────────────────────────

fn sample(day: i32, hours: u32, numen: i64, gold: i64, gems: u32) -> RateSample {
    RateSample {
        day,
        run_secs: hours * 3_600,
        numen,
        gold,
        items: if gems > 0 {
            vec![("强化宝石".into(), gems)]
        } else {
            Vec::new()
        },
    }
}

#[test]
fn efficiency_is_the_median_of_the_last_seven_days() {
    // Arrange: per-hour numen 100, 300, 200 → median 200; a burst day of
    // 9000/h older than seven days is ignored.
    let samples = vec![
        sample(DAY - 9, 1, 9_000, 0, 0),
        sample(DAY - 3, 2, 200, 20_000, 2),
        sample(DAY - 2, 1, 300, 30_000, 0),
        sample(DAY - 1, 1, 200, 10_000, 4),
    ];

    // Act
    let rate = offline::efficiency(&samples, DAY);

    // Assert
    assert_eq!(rate.numen, 200);
    assert_eq!(rate.gold, 10_000);
    assert_eq!(rate.items, vec![("强化宝石".to_owned(), 1_000)]);
    assert_eq!(rate.sample_days, 3);
}

#[test]
fn efficiency_is_capped_per_hour() {
    // Arrange
    let samples = vec![sample(DAY, 1, 1_000_000, 50_000_000, 500)];

    // Act
    let rate = offline::efficiency(&samples, DAY);

    // Assert
    assert_eq!(rate.numen, offline::CAP_NUMEN_PER_HOUR);
    assert_eq!(rate.gold, offline::CAP_GOLD_PER_HOUR);
    assert_eq!(rate.items[0].1, offline::CAP_ITEM_MILLI_PER_HOUR);
}

#[test]
fn days_with_less_than_ten_minutes_of_running_do_not_count() {
    // Arrange
    let samples = vec![RateSample {
        day: DAY,
        run_secs: 300,
        numen: 500,
        ..RateSample::default()
    }];

    // Act
    let rate = offline::efficiency(&samples, DAY);

    // Assert
    assert_eq!(rate, HourlyRate::default());
}

#[test]
fn minute_samples_accumulate_per_day_and_keep_seven_days() {
    // Arrange
    let mut samples: Vec<RateSample> = (0..7).map(|offset| sample(DAY - 7 + offset, 1, 1, 1, 0)).collect();
    let delta = offline::MinuteDelta {
        run_secs: 60,
        numen: 5,
        gold: 100,
        items: BTreeMap::from([("铁矿石".to_owned(), 2)]),
    };

    // Act
    offline::record_minute(&mut samples, DAY, &delta);
    offline::record_minute(&mut samples, DAY, &delta);

    // Assert
    assert_eq!(samples.len(), 7);
    assert_eq!(samples.first().unwrap().day, DAY - 6);
    let today = samples.last().unwrap();
    assert_eq!((today.day, today.run_secs, today.numen, today.gold), (DAY, 120, 10, 200));
    assert_eq!(today.items, vec![("铁矿石".to_owned(), 4)]);
}

#[test]
fn the_rate_tracker_counts_a_minute_of_the_same_run_only() {
    // Arrange
    let mut statistics = crate::assistant::Statistics {
        running_ms: 60_000,
        numen: 10,
        ..Default::default()
    };
    let (first, none) = offline::RateTracker::observe(None, true, 7, &statistics, 1_000);
    statistics.running_ms = 120_000;
    statistics.numen = 16;
    statistics.items_gained.insert("铁矿石".into(), 3);

    // Act
    let (_, delta) = offline::RateTracker::observe(first.as_ref(), true, 7, &statistics, 1_500);
    let (_, other_run) = offline::RateTracker::observe(first.as_ref(), true, 8, &statistics, 1_500);
    let (stopped, _) = offline::RateTracker::observe(first.as_ref(), false, 7, &statistics, 1_500);

    // Assert
    assert!(none.is_none());
    let delta = delta.expect("a minute of the same run");
    assert_eq!((delta.run_secs, delta.numen, delta.gold), (60, 6, 500));
    assert_eq!(delta.items.get("铁矿石"), Some(&3));
    assert!(other_run.is_none());
    assert!(stopped.is_none());
}

fn offline_player(rate: HourlyRate, manage_secs: i32) -> PlayerState {
    let mut player = player(AscClass::Fourth);
    player.manage_time_seconds = manage_secs;
    player.afk.offline.enabled = true;
    player.afk.offline.since_unix_ms = 1;
    player.afk.offline.rate = Some(rate);
    player
}

fn rate() -> HourlyRate {
    HourlyRate {
        numen: 100,
        gold: 10_000,
        items: vec![("强化宝石".into(), 1_000)],
        sample_days: 3,
    }
}

#[test]
fn settlement_pays_seventy_percent_of_the_free_eight_hours() {
    // Arrange
    let mut player = offline_player(rate(), 0);

    // Act
    let settlement = offline::settle(&mut player, &[(DAY, 10 * 3_600)], 99, |_| true).unwrap();

    // Assert
    let report = &settlement.report;
    assert_eq!(report.offline_secs, 10 * 3_600);
    assert_eq!(report.settled_secs, 8 * 3_600);
    assert_eq!((report.free_secs, report.extra_secs), (8 * 3_600, 0));
    assert_eq!(report.numen, 560, "100/h × 8 h × 70%");
    assert_eq!(report.gold, 56_000);
    assert_eq!(report.items, vec![("强化宝石".to_owned(), 5)], "5.6 rounds down");
    assert_eq!(settlement.manage_secs_used, 0);
    assert_eq!(player.afk.offline.since_unix_ms, 0);
    assert!(player.afk.offline.rate.is_none());
}

#[test]
fn trust_time_extends_the_day_to_at_most_sixteen_hours() {
    // Arrange: 20 h offline, 10 h of 托管 time.
    let mut player = offline_player(rate(), 10 * 3_600);

    // Act
    let settlement = offline::settle(&mut player, &[(DAY, 20 * 3_600)], 99, |_| true).unwrap();

    // Assert
    assert_eq!(settlement.report.free_secs, 8 * 3_600);
    assert_eq!(settlement.report.extra_secs, 8 * 3_600);
    assert_eq!(settlement.manage_secs_used, 8 * 3_600);
    assert_eq!(settlement.report.numen, 1_120);
}

#[test]
fn the_daily_allowance_is_shared_by_every_logout_of_that_day() {
    // Arrange: 6 h already settled today.
    let mut player = offline_player(rate(), 0);
    player.afk.offline.used_day = DAY;
    player.afk.offline.used_free_secs = 6 * 3_600;

    // Act
    let settlement = offline::settle(&mut player, &[(DAY, 5 * 3_600)], 99, |_| true).unwrap();

    // Assert
    assert_eq!(settlement.report.settled_secs, 2 * 3_600);
    assert_eq!(player.afk.offline.used_free_secs, 8 * 3_600);
}

#[test]
fn each_offline_day_has_its_own_allowance_up_to_seven_days() {
    // Arrange: ten full days offline.
    let mut player = offline_player(rate(), 0);
    let segments: Vec<(i32, u32)> = (0..10).map(|day| (DAY - 9 + day, 86_400)).collect();

    // Act
    let settlement = offline::settle(&mut player, &segments, 99, |_| true).unwrap();

    // Assert
    assert_eq!(settlement.report.settled_secs, 7 * 8 * 3_600);
    assert_eq!(player.afk.offline.used_day, DAY);
}

#[test]
fn unknown_items_are_not_granted() {
    // Arrange
    let mut player = offline_player(rate(), 0);

    // Act
    let settlement = offline::settle(&mut player, &[(DAY, 3_600)], 99, |_| false).unwrap();

    // Assert
    assert!(settlement.report.items.is_empty());
}

#[test]
fn offline_time_is_split_at_local_midnight() {
    // Arrange: days are ten seconds long in this test clock.
    let day_at = |ms: u64| (ms / 10_000) as i32;
    let day_start = |day: i32| u64::try_from(day).unwrap() * 10_000;

    // Act
    let segments = offline::split_by_day(5_000, 25_000, day_at, day_start);

    // Assert
    assert_eq!(segments, vec![(0, 5), (1, 10), (2, 5)]);
}

#[test]
fn going_offline_records_the_efficiency_only_when_enabled() {
    // Arrange
    let mut disabled = player(AscClass::Fourth);
    let mut enabled = player(AscClass::Fourth);
    enabled.afk.offline.enabled = true;
    enabled.afk.offline.samples = vec![sample(DAY, 1, 100, 0, 0)];

    // Act
    let disabled_began = offline::begin(&mut disabled, 5_000, DAY);
    let enabled_began = offline::begin(&mut enabled, 5_000, DAY);

    // Assert
    assert!(!disabled_began);
    assert!(enabled_began);
    assert_eq!(enabled.afk.offline.since_unix_ms, 5_000);
    assert_eq!(enabled.afk.offline.rate.as_ref().unwrap().numen, 100);
    assert!(enabled.afk.validate().is_ok());
}
