#![cfg(test)]


use rand::SeedableRng;
use xlqy3_shared::afk::{Commission, CommissionKind};
use xlqy3_shared::models::{AscClass, PlayerState};

use super::daily::Context;
use super::daily_declaration::{production_for_tests, DailyCatalogue};
use super::commissions;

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
        display: Some(crate::afk::activity::test_display()),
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
        completed.extend(commissions::record_kill(&mut player, &context(DAY), "黑熊", 0, "巫山"));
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
        commissions::record_kill(&mut player, &context(DAY), name, 0, map);
    }

    // Assert
    let progress: Vec<u16> = player.afk.commissions.iter().map(|c| c.progress).collect();
    assert_eq!(progress, [1, 0]);
}
