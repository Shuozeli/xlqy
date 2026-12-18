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
        level: 120,
        asc_class: asc,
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
    let numen_before = player.numen;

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
    assert_eq!(player.numen, numen_before + numen_reward);
    assert_eq!(player.welfare.commission_points, crate::rewards::COMMISSION_POINTS);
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


#[test]
fn v3_retires_offline_afk_completely() {
    let mut player = PlayerState::default();
    player.afk.offline.enabled = true;
    assert!(!offline::begin(&mut player, 1_700_000_000_000, 20_000));
    assert!(offline::settle(&mut player, &[(20_000, 3_600)], 1_700_003_600_000, |_| true).is_none());
    assert_eq!(offline::allowance_left(&player, 20_000), (0, 0));
}
