#![cfg(test)]

use std::collections::BTreeMap;

use rand::SeedableRng;
use xlqy3_shared::afk::{CommissionKind, HourlyRate, RateSample};
use xlqy3_shared::models::{AscClass, PlayerState};

use super::declaration::{CommissionCatalogue, EntryKind, SpawnIndex};
use super::{commissions, offline};
use crate::items::ItemCatalogue;

/// The production goal rules (`GameData::goals` of a test world).
fn goal_rules() -> Option<&'static crate::goals::GoalRules> {
    Some(crate::goals::test_rules())
}

const DAY: i32 = 20_400;

/// Every declared target spawns (unit tests do not load maps).
struct AnySpawn;

impl SpawnIndex for AnySpawn {
    fn spawns(&self, _map: &str, _name: &str, _kind: EntryKind) -> bool {
        true
    }
}

/// Nothing spawns.
struct NoSpawn;

impl SpawnIndex for NoSpawn {
    fn spawns(&self, _map: &str, _name: &str, _kind: EntryKind) -> bool {
        false
    }
}

fn declaration_text() -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../data/afk/daily_commissions.json");
    std::fs::read_to_string(path).expect("commission declaration")
}

fn catalogue() -> CommissionCatalogue {
    CommissionCatalogue::parse(&declaration_text(), &ItemCatalogue::default(), &AnySpawn)
        .expect("valid declaration")
}

fn player(asc: AscClass) -> PlayerState {
    PlayerState {
        name: "委托测试".into(),
        progress: xlqy3_shared::models::PlayerProgress {
            level: 120,
            ..Default::default()
        },
        profile: xlqy3_shared::models::PlayerProfile {
            asc_class: asc,
            ..Default::default()
        },
        ..PlayerState::default()
    }
}

fn rolled(asc: AscClass, seed: u64) -> PlayerState {
    let mut player = player(asc);
    let mut rng = rand::rngs::StdRng::seed_from_u64(seed);
    commissions::roll(&mut player, &catalogue(), DAY, &mut rng, |_| false);
    player
}

// ── 每日委托 ─────────────────────────────────────────────────────────────────

#[test]
fn production_declaration_parses() {
    // Arrange
    let raw = declaration_text();

    // Act
    let catalogue = CommissionCatalogue::parse(&raw, &ItemCatalogue::default(), &AnySpawn);

    // Assert
    let catalogue = catalogue.expect("valid declaration");
    assert_eq!(catalogue.per_day, 3);
    assert!(catalogue.tier_for(4, 120).is_some());
    assert!(catalogue.tier_for(0, 30).is_some());
}

#[test]
fn unknown_declaration_version_fails_closed() {
    // Arrange
    let raw = declaration_text().replacen("\"version\": 1", "\"version\": 2", 1);

    // Act
    let result = CommissionCatalogue::parse(&raw, &ItemCatalogue::default(), &AnySpawn);

    // Assert
    assert!(result.is_err());
}

#[test]
fn a_target_that_is_not_a_fixed_spawn_fails_closed() {
    // Arrange
    let raw = declaration_text();

    // Act
    let result = CommissionCatalogue::parse(&raw, &ItemCatalogue::default(), &NoSpawn);

    // Assert
    assert!(result.is_err());
}

#[test]
fn a_new_day_draws_three_distinct_commissions_of_the_stage_tier() {
    // Arrange / Act
    let player = rolled(AscClass::Fourth, 7);

    // Assert
    let commissions = &player.afk.commissions;
    assert_eq!(commissions.len(), 3);
    assert_eq!(player.afk.commission_day, DAY);
    let tier = catalogue().tier_for(4, 120).unwrap().clone();
    for commission in commissions {
        assert!(tier.entries.iter().any(|entry| entry.id == commission.id));
        assert!(!commission.accepted && !commission.completed);
    }
    let mut ids: Vec<&str> = commissions.iter().map(|c| c.id.as_str()).collect();
    ids.dedup();
    assert_eq!(ids.len(), 3);
}

#[test]
fn gather_entries_are_drawn_only_for_a_character_who_can_gather() {
    // Arrange / Act
    let draws: Vec<PlayerState> = (0..40).map(|seed| rolled(AscClass::Mortal, seed)).collect();

    // Assert
    assert!(draws
        .iter()
        .flat_map(|player| player.afk.commissions.iter())
        .all(|commission| commission.kind == CommissionKind::Kill));
}

#[test]
fn the_same_day_never_redraws() {
    // Arrange
    let mut player = rolled(AscClass::Fourth, 1);
    let before = player.afk.commissions.clone();

    // Act
    let changed = commissions::roll(
        &mut player,
        &catalogue(),
        DAY,
        &mut rand::rngs::StdRng::seed_from_u64(99),
        |_| true,
    );

    // Assert
    assert!(!changed);
    assert_eq!(player.afk.commissions, before);
}

#[test]
fn kills_count_only_after_acceptance_and_on_the_declared_map() {
    // Arrange
    let catalogue = catalogue();
    let items = ItemCatalogue::default();
    let mut player = rolled(AscClass::Fourth, 3);
    let target = player.afk.commissions[0].clone();

    // Act
    commissions::record_kill(
        &mut player,
        &catalogue,
        &items,
        goal_rules(),
        &target.target,
        &target.map,
        DAY,
    );
    let before_accept = player.afk.commissions[0].progress;
    commissions::accept_all(&mut player, DAY);
    commissions::record_kill(
        &mut player,
        &catalogue,
        &items,
        goal_rules(),
        &target.target,
        "别的地图",
        DAY,
    );
    commissions::record_kill(
        &mut player,
        &catalogue,
        &items,
        goal_rules(),
        &target.target,
        &target.map,
        DAY,
    );

    // Assert
    assert_eq!(before_accept, 0);
    assert_eq!(player.afk.commissions[0].progress, 1);
}

#[test]
fn reaching_the_count_completes_rewards_ledgers_and_credits_activity() {
    // Arrange
    let catalogue = catalogue();
    let items = crate::pet_mount::test_items();
    let mut player = rolled(AscClass::Fourth, 5);
    commissions::accept_all(&mut player, DAY);
    let target = player.afk.commissions[0].clone();
    let (tier, _) = catalogue.entry(&target.id).unwrap();
    let numen_reward: i32 = tier
        .rewards
        .iter()
        .filter_map(|reward| match reward {
            crate::reward_grant::RewardEntry::Numen { amount } => Some(*amount),
            _ => None,
        })
        .sum();
    let numen_before = player.progress.numen;

    // Act
    let mut completed = Vec::new();
    for _ in 0..target.required {
        completed.extend(commissions::record_kill(
            &mut player,
            &catalogue,
            items,
            goal_rules(),
            &target.target,
            &target.map,
            DAY,
        ));
    }
    let extra = commissions::record_kill(
        &mut player,
        &catalogue,
        items,
        goal_rules(),
        &target.target,
        &target.map,
        DAY,
    );

    // Assert
    assert_eq!(completed.len(), 1);
    assert!(extra.is_empty(), "a completed commission never pays twice");
    assert!(player.afk.commissions[0].completed);
    assert_eq!(player.progress.numen, numen_before + numen_reward);
    assert_eq!(
        player.welfare.commission_points,
        crate::rewards::COMMISSION_POINTS
    );
    assert!(player
        .welfare
        .pending_grants
        .iter()
        .any(|grant| grant.source == format!("{}:{}", commissions::LEDGER_KIND, target.id)));
    assert!(player.afk.validate().is_ok());
}

#[test]
fn instance_kills_count_for_their_base_map() {
    // Arrange
    let catalogue = catalogue();
    let items = ItemCatalogue::default();
    let mut player = rolled(AscClass::Fourth, 11);
    commissions::accept_all(&mut player, DAY);
    let target = player.afk.commissions[0].clone();
    let instance = xlqy3_shared::map_key::instance_key(&target.map, "tower", "1");

    // Act
    commissions::record_kill(
        &mut player,
        &catalogue,
        &items,
        goal_rules(),
        &target.target,
        &instance,
        DAY,
    );

    // Assert
    assert_eq!(player.afk.commissions[0].progress, 1);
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
    let mut samples: Vec<RateSample> = (0..7)
        .map(|offset| sample(DAY - 7 + offset, 1, 1, 1, 0))
        .collect();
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
    assert_eq!(
        (today.day, today.run_secs, today.numen, today.gold),
        (DAY, 120, 10, 200)
    );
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
    player.clocks.manage_time_seconds = manage_secs;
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
    assert_eq!(
        report.items,
        vec![("强化宝石".to_owned(), 5)],
        "5.6 rounds down"
    );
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
