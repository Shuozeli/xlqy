use super::super::{ActivityKind, Config, Runtime, Statistics, StopReason, TargetLease};

fn config() -> Config {
    Config {
        activities: Vec::new(),
        attack_skills: Vec::new(),
        support_skills: Vec::new(),
    }
}

#[test]
fn stop_and_restart_preserve_source_statistics() {
    // Arrange
    let mut runtime = Runtime::default();
    runtime.start_at(1, 0, config(), 100).unwrap();
    runtime.statistics.kills = 3;
    runtime.statistics.experience = 12_345;
    runtime
        .statistics
        .items_gained
        .insert("item:lotus".into(), 2);

    // Act
    runtime.stop(StopReason::UserRequested);
    runtime
        .start_at(2, runtime.revision, config(), 5_000)
        .unwrap();

    // Assert
    assert_eq!(runtime.statistics.kills, 3);
    assert_eq!(runtime.statistics.experience, 12_345);
    assert_eq!(runtime.statistics.items_gained.get("item:lotus"), Some(&2));
}

#[test]
fn explicit_clear_resets_all_basic_and_categorized_statistics() {
    // Arrange
    let mut runtime = Runtime::default();
    runtime.start_at(1, 0, config(), 100).unwrap();
    runtime.statistics = Statistics {
        running_ms: 8_000,
        numen: -15,
        pickup_attempts: 2,
        gather_attempts: 3,
        mining_attempts: 4,
        skinning_attempts: 5,
        named_items: vec![named("莲花", 3)],
        named_kills: vec![named("山狼", 4)],
        kills: 4,
        gathered: [("item:ore".into(), 2)].into(),
        experience: 98_765,
        currencies: [("gold".into(), 50)].into(),
        items_gained: [("item:lotus".into(), 3)].into(),
        items_consumed: [("item:medicine".into(), 7)].into(),
        failures: [("action-rejected", 1)].into(),
        ..Statistics::default()
    };
    runtime.record_item_use_attempt("小还丹");
    runtime.record_item_use_attempt("土地符");

    // Act
    runtime.clear_statistics();

    // Assert
    assert_eq!(runtime.statistics, Default::default());
    assert!(runtime.item_use_attempts.is_empty());
}

fn named(name: &str, amount: u64) -> xlqy3_shared::models::AssistantNamedCount {
    xlqy3_shared::models::AssistantNamedCount {
        name: name.into(),
        amount,
    }
}

fn callback(runtime: &mut Runtime, now: u64, actor: &super::super::PlayerObservation) {
    runtime.medicine_tick(
        now,
        &Default::default(),
        &Default::default(),
        &Default::default(),
    );
    runtime.main_loop_tick(now, actor, &[], &[]);
}

#[test]
fn admitted_callback_counts_once_not_elapsed_time_and_retains_signed_resource_deltas() {
    // Arrange
    let mut runtime = Runtime::default();
    runtime.start_at(1, 0, config(), 750).unwrap();
    runtime.reset_statistics_baseline(500, 50);
    let mut actor = super::player();
    actor.experience = 400;
    actor.numen = 75;
    actor.casting_or_gathering = true;
    callback(&mut runtime, 750, &actor);

    // Act: duplicate and sub-second observations do not recount a receipt;
    // a nineteen-second event-loop stall is still only one source callback.
    for now in [1_750, 1_750, 1_850, 20_750] {
        callback(&mut runtime, now, &actor);
    }

    // Assert
    let stats = runtime.export_statistics();
    assert_eq!(stats.running_ms, 2_000);
    assert_eq!(stats.experience, -100);
    assert_eq!(stats.numen, 25);
    assert_eq!(stats.sequence, 0);
    assert_eq!(runtime.presented_statistics().running_ms, 0);
}

#[test]
fn zero_baseline_does_not_count_first_observation_but_updates_for_next_callback() {
    // Arrange
    let mut runtime = Runtime::default();
    runtime.start_at(1, 0, config(), 0).unwrap();
    let mut actor = super::player();
    actor.experience = 100;
    actor.numen = 10;
    callback(&mut runtime, 0, &actor);
    callback(&mut runtime, 1_000, &actor);
    actor.experience = -5;
    actor.numen = 0;

    // Act
    callback(&mut runtime, 2_000, &actor);

    // Assert
    assert_eq!(runtime.statistics.experience, -105);
    assert_eq!(runtime.statistics.numen, -10);
    assert_eq!(runtime.statistics_baseline, (-5, 0));
}

#[test]
fn stopped_and_dead_callbacks_skip_statistics_but_busy_and_charm_callbacks_count() {
    // Arrange
    let mut runtime = Runtime::default();
    let mut actor = super::player();
    actor.experience = 100;
    actor.numen = 10;
    callback(&mut runtime, 0, &actor);
    callback(&mut runtime, 1_000, &actor); // stopped
    runtime.start_at(1, 0, config(), 1_000).unwrap();
    runtime.reset_statistics_baseline(100, 10);
    actor.dead = true;
    actor.experience = 50;
    callback(&mut runtime, 2_000, &actor); // dead
    actor.dead = false;
    actor.exclusive_activity = true;
    callback(&mut runtime, 3_000, &actor); // busy source MainLoop still counts
    actor.exclusive_activity = false;
    runtime.begin_charm_use();

    // Act
    callback(&mut runtime, 4_000, &actor);

    // Assert
    assert_eq!(runtime.statistics.running_ms, 2_000);
    assert_eq!(runtime.statistics.experience, -50);
}

#[test]
fn each_living_to_dead_boundary_counts_once_and_resumes_the_same_run() {
    // Arrange
    let mut runtime = Runtime::default();
    runtime.start_at(1, 0, config(), 0).unwrap();
    let mut actor = super::player();
    actor.dead = true;

    // Act: repeated source callbacks observe the same death, then a revival
    // and a second distinct death without stopping or restarting the run.
    callback(&mut runtime, 0, &actor);
    callback(&mut runtime, 1_000, &actor);
    actor.dead = false;
    callback(&mut runtime, 2_000, &actor);
    actor.dead = true;
    callback(&mut runtime, 3_000, &actor);
    runtime.refresh_statistics();

    // Assert
    assert_eq!(runtime.statistics.deaths, 2);
    assert_eq!(runtime.presented_statistics().deaths, 2);
    assert_eq!(runtime.run_id, 1);
    assert_eq!(runtime.revision, 1);
    assert_eq!(runtime.phase, super::super::Phase::Suspended);
}

#[test]
fn expired_callback_ticket_does_not_count_statistics() {
    // Arrange
    let mut runtime = Runtime::default();
    runtime.start_at(1, 0, config(), 0).unwrap();
    runtime.medicine_tick(
        0,
        &Default::default(),
        &Default::default(),
        &Default::default(),
    );
    runtime.medicine_tick(
        1_000,
        &Default::default(),
        &Default::default(),
        &Default::default(),
    );

    // Act
    runtime.main_loop_tick(1_100, &super::player(), &[], &[]);
    runtime.main_loop_tick(1_000, &super::player(), &[], &[]);

    // Assert
    assert_eq!(runtime.statistics.running_ms, 0);
}

#[test]
fn source_sixtieth_global_callback_refreshes_cache_without_resetting_run_clock() {
    // Arrange
    let mut runtime = Runtime::default();
    let mut actor = super::player();
    actor.casting_or_gathering = true;
    for tick in 0..59 {
        callback(&mut runtime, tick * 1_000, &actor);
    }
    runtime.start_at(1, 0, config(), 58_000).unwrap();
    callback(&mut runtime, 59_000, &actor);
    assert_eq!(runtime.presented_statistics().running_ms, 0);

    // Act
    callback(&mut runtime, 60_000, &actor);

    // Assert: two running callbacks, not sixty seconds since Run.
    assert_eq!(runtime.presented_statistics().running_ms, 2_000);
    assert_eq!(runtime.presented_statistics().sequence, 1);
    assert!(runtime.take_statistics_refresh_due());
    assert!(!runtime.take_statistics_refresh_due());
}

#[test]
fn clear_resets_baselines_and_increments_published_sequence_without_control_changes() {
    // Arrange
    let mut runtime = Runtime::default();
    runtime.start_at(1, 0, config(), 0).unwrap();
    runtime.statistics.experience = 99;
    runtime.refresh_statistics();
    runtime.reset_statistics_baseline(10, 20);
    let revision = runtime.revision;
    let mut actor = super::player();
    actor.experience = 110;
    actor.numen = 55;
    callback(&mut runtime, 0, &actor);

    // Act
    runtime.clear_statistics_with_baseline(100, 50);
    callback(&mut runtime, 1_000, &actor);

    // Assert
    assert_eq!(runtime.revision, revision);
    assert_eq!(runtime.statistics.experience, 10);
    assert_eq!(runtime.statistics.numen, 5);
    assert_eq!(runtime.presented_statistics().experience, 0);
    assert_eq!(runtime.presented_statistics().sequence, 2);
}

#[test]
fn item_quantities_and_use_attempts_are_separate_ordered_by_first_name_occurrence() {
    // Arrange
    let mut runtime = Runtime::default();
    runtime.record_item_received("停机奖励", 10);
    runtime.record_item_use_attempt("停机用药");
    runtime.start_at(1, 0, config(), 0).unwrap();

    // Act
    runtime.record_item_received("紫水晶", 3);
    runtime.record_item_received("白水晶", 2);
    runtime.record_item_received("紫水晶", 4);
    runtime.record_item_use_attempt("小还丹");
    runtime.record_item_use_attempt("土地符");
    runtime.record_item_use_attempt("小还丹");

    // Assert
    assert_eq!(
        runtime.statistics.named_items,
        [named("紫水晶", 7), named("白水晶", 2)]
    );
    assert_eq!(
        runtime.statistics.named_uses,
        [named("小还丹", 2), named("土地符", 1)]
    );
    assert!(runtime.statistics.items_consumed.is_empty());
    assert_eq!(runtime.statistics.pickup_attempts, 0);
}

#[test]
fn emitted_resource_and_pickup_requests_count_attempts_before_acceptance() {
    // Arrange
    let mut runtime = Runtime::default();
    runtime.start_at(1, 0, config(), 0).unwrap();
    let actor = super::player();
    let target = super::target(
        "resource",
        "矿石",
        super::super::TargetCapability::MineNode,
        1_000,
    );
    let mut counts = Vec::new();

    // Act: simulate rejected replies releasing the pending action, not rewards.
    for activity in [
        ActivityKind::Gather,
        ActivityKind::Mine,
        ActivityKind::Skin,
        ActivityKind::Pickup,
    ] {
        let emitted = if activity == ActivityKind::Pickup {
            runtime.drive_pickup(&actor, &target)
        } else {
            runtime.drive_resource(&actor, &target, activity)
        };
        counts.push(emitted.len());
        runtime.pending_action_id = None;
    }

    // Assert
    assert_eq!(counts, [1, 1, 1, 1]);
    assert_eq!(runtime.statistics.pickup_attempts, 1);
    assert_eq!(runtime.statistics.gather_attempts, 1);
    assert_eq!(runtime.statistics.mining_attempts, 1);
    assert_eq!(runtime.statistics.skinning_attempts, 1);
    assert!(runtime.statistics.named_items.is_empty());
}

#[test]
fn navigating_to_resources_and_pending_requests_do_not_count_as_new_attempts() {
    // Arrange
    let mut runtime = Runtime::default();
    runtime.start_at(1, 0, config(), 0).unwrap();
    let actor = super::player();
    let target = super::target(
        "resource",
        "矿石",
        super::super::TargetCapability::MineNode,
        2_000,
    );

    // Act
    runtime.drive_resource(&actor, &target, ActivityKind::Mine);
    runtime.drive_resource(&actor, &target, ActivityKind::Mine);

    // Assert
    assert_eq!(runtime.statistics.mining_attempts, 0);
}

#[test]
fn observed_retained_target_death_counts_named_kill_once_but_disappearance_does_not() {
    // Arrange
    let mut runtime = Runtime::default();
    runtime
        .start_at(
            1,
            0,
            super::config(vec![super::activity(ActivityKind::Combat)]),
            0,
        )
        .unwrap();
    let actor = super::player();
    let mut target = super::target("wolf", "山狼", super::super::TargetCapability::Enemy, 1_000);
    target.source_dead = true;
    target.life = 0;
    runtime.target = Some(TargetLease {
        entity_id: target.entity_id.clone(),
        activity: ActivityKind::Combat,
        acquired_at_ms: 0,
        last_observed_at_ms: 0,
    });

    // Act
    runtime.tick_admitted(1_000, &actor, &[target.clone()], &[], Some(1));
    runtime.tick_admitted(2_000, &actor, &[target], &[], Some(2));
    runtime.target = Some(TargetLease {
        entity_id: "missing".into(),
        activity: ActivityKind::Combat,
        acquired_at_ms: 0,
        last_observed_at_ms: 0,
    });
    runtime.tick_admitted(3_000, &actor, &[], &[], Some(3));

    // Assert
    assert_eq!(runtime.statistics.kills, 1);
    assert_eq!(runtime.statistics.named_kills, [named("山狼", 1)]);
}

#[test]
fn restoring_statistics_preserves_live_history_and_name_order_across_restart() {
    // Arrange
    let mut old = Runtime::default();
    old.start_at(1, 0, config(), 0).unwrap();
    old.record_item_received("紫水晶", 3);
    old.record_item_received("白水晶", 2);
    old.record_item_use_attempt("小还丹");
    old.statistics.running_ms = 17_000;
    old.refresh_statistics();
    old.record_item_received("紫水晶", 1); // after the last published UI snapshot
    let saved = old.export_statistics();
    let mut restored = Runtime::default();

    // Act
    restored.restore_statistics(&saved);
    restored.start_at(2, 0, config(), 100_000).unwrap();
    restored.reset_statistics_baseline(500, 50);

    // Assert
    assert_eq!(restored.export_statistics(), saved);
    assert_eq!(restored.presented_statistics(), &saved);
    assert_eq!(
        restored.statistics.named_items,
        [named("紫水晶", 4), named("白水晶", 2)]
    );
    assert_eq!(restored.item_use_attempts.get("小还丹"), Some(&1));
}

#[test]
fn explicit_clear_preserves_the_running_action_and_control_state() {
    // Arrange
    let mut runtime = Runtime::default();
    runtime.start_at(7, 0, config(), 100).unwrap();
    runtime.target = Some(TargetLease {
        entity_id: "ore:1".into(),
        activity: ActivityKind::Mine,
        acquired_at_ms: 100,
        last_observed_at_ms: 200,
    });
    runtime.navigate(ActivityKind::Mine, "ore:1", 71, 35);
    runtime.main_loop_ticket = Some((1_100, 1));
    runtime.statistics.kills = 3;
    runtime.record_item_use_attempt("小还丹");
    let before = runtime.clone();

    // Act
    runtime.clear_statistics();

    // Assert: Button13 clears history without stopping or retargeting the run.
    assert_eq!(runtime.run_id, before.run_id);
    assert_eq!(runtime.revision, before.revision);
    assert_eq!(runtime.phase, before.phase);
    assert_eq!(runtime.config, before.config);
    assert_eq!(runtime.target, before.target);
    assert_eq!(runtime.pending_navigation_id, before.pending_navigation_id);
    assert_eq!(runtime.pending_action_id, before.pending_action_id);
    assert_eq!(runtime.started_at_server_ms, before.started_at_server_ms);
    assert_eq!(runtime.next_navigation_id, before.next_navigation_id);
    assert_eq!(runtime.main_loop_ticket, before.main_loop_ticket);
    assert_eq!(runtime.statistics, Default::default());
    assert!(runtime.item_use_attempts.is_empty());
}
