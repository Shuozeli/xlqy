use super::super::{medicine, Config, Intent, PlayerObservation, Runtime, StopReason, TimerIndex};
use crate::{skills::SkillCatalogue, world::World};
use std::collections::HashMap;
use xlqy3_shared::models::{EntityState, ItemContainer, PendingCraft, PendingItemUse, PlayerState};

fn config() -> Config {
    Config {
        activities: vec![],
        attack_skills: vec![],
        support_skills: vec![],
    }
}

fn fixture() -> (Runtime, PlayerObservation) {
    let world = World::new(
        HashMap::new(),
        SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    let player = PlayerState {
        name: "节拍测试".into(),
        life: 100,
        life_max: 100,
        ..Default::default()
    };
    let observed = crate::assistant::observe_world(&player, &world, None).player;
    let mut runtime = Runtime::default();
    runtime.start_at(1, 0, config(), 750).unwrap();
    (runtime, observed)
}

#[test]
fn vending_crafting_and_item_use_do_not_synthetically_suspend_on_normal() {
    // Arrange: original MainLoop enters OnNormal for each of these states;
    // only NPC_MAGIC, NPC_GET and NPC_DIG are early-return state gates.
    let world = World::new(
        HashMap::new(),
        SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    for activity in ["vending", "crafting", "item-use"] {
        let mut player = PlayerState {
            name: "原版活动节拍".into(),
            life: 100,
            life_max: 100,
            ..Default::default()
        };
        match activity {
            "vending" => {
                player.on_sale = true;
                player.entity_state = EntityState::Sit;
            }
            "crafting" => {
                player.pending_craft = Some(PendingCraft {
                    discard_guard: 0,
                    ticks_remaining: 2,
                    ..Default::default()
                })
            }
            "item-use" => {
                player.pending_item_use = Some(PendingItemUse {
                    container: ItemContainer::Bag,
                    slot: 0,
                    expected_item: Default::default(),
                    script_file: "test-script".into(),
                    ticks_remaining: 2,
                })
            }
            _ => unreachable!(),
        }
        let observed = crate::assistant::observe_world(&player, &world, None).player;
        let mut runtime = Runtime::default();
        runtime.start_at(1, 0, config(), 750).unwrap();
        medicine_callback(&mut runtime, 750);
        medicine_callback(&mut runtime, 1_750);

        // Act: the callback remains a running OnNormal decision, even if a
        // subsequent ordinary movement/skill command would be rejected.
        let actions = runtime.main_loop_tick(1_750, &observed, &[], &[]);

        // Assert
        assert!(!observed.exclusive_activity, "{activity}");
        assert_ne!(runtime.phase, super::super::Phase::Suspended, "{activity}");
        assert!(
            matches!(actions.as_slice(), [Intent::NavigateToRoam { .. }]),
            "{activity}: {actions:?}"
        );
    }
}

fn medicine_callback(runtime: &mut Runtime, now: u64) -> Option<medicine::Decision> {
    runtime.medicine_tick(
        now,
        &Default::default(),
        &Default::default(),
        &Default::default(),
    )
}

#[test]
fn production_decision_waits_for_the_same_callback_as_medicine_not_a_unix_boundary() {
    // Arrange
    let (mut runtime, player) = fixture();
    let mut observed = Vec::new();
    // Act
    for now in [750, 1_000, 1_749, 1_750, 1_750, 1_999] {
        let medicine = medicine_callback(&mut runtime, now);
        let actions = runtime.main_loop_tick(now, &player, &[], &[]);
        observed.push((medicine.is_some(), !actions.is_empty()));
    }
    // Assert
    assert_eq!(
        observed,
        [
            (false, false),
            (false, false),
            (false, false),
            (true, true),
            (false, false),
            (false, false)
        ]
    );
}

#[test]
fn callback_counter_is_source_invocation_count_and_a_ticket_can_only_be_consumed_once() {
    // Arrange
    let (mut runtime, _) = fixture();
    medicine_callback(&mut runtime, 750);
    let mut counters = vec![];
    // Act: a nineteen-second stall is still one m_Timer++.
    for now in [1_750, 20_750, 21_750, 22_750] {
        medicine_callback(&mut runtime, now);
        counters.push(runtime.take_main_loop_callback(now));
        counters.push(runtime.take_main_loop_callback(now));
    }
    // Assert: OnEscape can use this count %4, not now_ms/1000 %4.
    assert_eq!(
        counters,
        [Some(1), None, Some(2), None, Some(3), None, Some(4), None]
    );
}

#[test]
fn late_main_loop_callback_adds_one_skill_slot_credit_not_elapsed_wall_seconds() {
    // Arrange: the source starts each slot at 10,000, and a cast consumes it.
    let (mut runtime, player) = fixture();
    let slot = TimerIndex::for_slot(false, 0);
    medicine_callback(&mut runtime, 750);
    runtime.slot_timers.consume(slot);

    // Act: a nineteen-second gap yields one MainLoop callback, not nineteen.
    assert!(medicine_callback(&mut runtime, 20_750).is_some());
    runtime.main_loop_tick(20_750, &player, &[], &[]);

    // Assert: Assistant.cpp calls AddSkillTime(1) exactly once per callback.
    assert!(runtime.slot_timers.ready(slot, 1_000));
    assert!(!runtime.slot_timers.ready(slot, 2_000));
}

#[test]
fn stopped_callbacks_preserve_skill_credit_until_the_next_running_callback() {
    // Arrange
    let (mut runtime, player) = fixture();
    let slot = TimerIndex::for_slot(false, 0);
    medicine_callback(&mut runtime, 750);
    runtime.slot_timers.consume(slot);
    runtime.stop(StopReason::UserRequested);

    // Act: MainLoop continues while the assistant is stopped, but returns
    // before AddSkillTime. Restarting must not catch up the stopped interval.
    medicine_callback(&mut runtime, 20_750);
    runtime.main_loop_tick(20_750, &player, &[], &[]);
    runtime
        .start_at(2, runtime.revision, config(), 20_750)
        .unwrap();
    medicine_callback(&mut runtime, 21_750);
    runtime.main_loop_tick(21_750, &player, &[], &[]);

    // Assert
    assert!(runtime.slot_timers.ready(slot, 1_000));
    assert!(!runtime.slot_timers.ready(slot, 2_000));
}

#[test]
fn dead_callback_freezes_skill_credit_until_one_living_callback() {
    // Arrange
    let (mut runtime, player) = fixture();
    let slot = TimerIndex::for_slot(false, 0);
    medicine_callback(&mut runtime, 750);
    runtime.slot_timers.consume(slot);
    let mut dead = player.clone();
    dead.dead = true;

    // Act: death returns before AddSkillTime, regardless of elapsed time.
    medicine_callback(&mut runtime, 20_750);
    runtime.main_loop_tick(20_750, &dead, &[], &[]);
    medicine_callback(&mut runtime, 21_750);
    runtime.main_loop_tick(21_750, &player, &[], &[]);

    // Assert
    assert!(runtime.slot_timers.ready(slot, 1_000));
    assert!(!runtime.slot_timers.ready(slot, 2_000));
}

#[test]
fn exchange_adds_one_skill_credit_per_living_main_loop_callback() {
    // Arrange: source emSwapItem still runs under m_Running=true.
    let (mut runtime, player) = fixture();
    let slot = TimerIndex::for_slot(false, 0);
    medicine_callback(&mut runtime, 750);
    runtime.slot_timers.consume(slot);
    runtime.enter_exchange(2, 750);

    // Act: a delayed exchange callback and a duplicate observation.
    medicine_callback(&mut runtime, 20_750);
    runtime.exchange_callback(20_750, &player);
    runtime.exchange_callback(20_750, &player);

    // Assert
    assert!(runtime.slot_timers.ready(slot, 1_000));
    assert!(!runtime.slot_timers.ready(slot, 2_000));
}

#[test]
fn non_due_duplicate_observation_does_not_erase_an_unconsumed_callback() {
    // Arrange
    let (mut runtime, _) = fixture();
    medicine_callback(&mut runtime, 750);
    medicine_callback(&mut runtime, 1_750);
    // Act
    let repeated = medicine_callback(&mut runtime, 1_750);
    let counter = runtime.take_main_loop_callback(1_750);
    // Assert
    assert!(repeated.is_none());
    assert_eq!(counter, Some(1));
}

#[test]
fn expired_callback_cannot_be_replayed_later_without_a_new_medicine_callback() {
    // Arrange
    let (mut runtime, player) = fixture();
    medicine_callback(&mut runtime, 750);
    medicine_callback(&mut runtime, 1_750);
    // Act
    let actions = runtime.main_loop_tick(1_850, &player, &[], &[]);
    // Assert
    assert!(actions.is_empty());
    assert!(runtime.take_main_loop_callback(1_750).is_none());
}

#[test]
fn cast_busy_callback_is_consumed_and_completion_cannot_grant_a_late_extra_action() {
    // Arrange
    let (mut runtime, mut player) = fixture();
    medicine_callback(&mut runtime, 750);
    medicine_callback(&mut runtime, 1_750);
    player.casting_or_gathering = true;
    assert!(runtime.main_loop_tick(1_750, &player, &[], &[]).is_empty());
    player.casting_or_gathering = false;
    // Act
    medicine_callback(&mut runtime, 1_850);
    let late = runtime.main_loop_tick(1_850, &player, &[], &[]);
    medicine_callback(&mut runtime, 2_750);
    let due = runtime.main_loop_tick(2_750, &player, &[], &[]);
    // Assert
    assert!(late.is_empty());
    assert!(matches!(due.as_slice(), [Intent::NavigateToRoam { .. }]));
}

#[test]
fn stop_restart_and_save_preserve_the_running_main_loop_epoch_and_counter() {
    // Arrange
    let (mut runtime, player) = fixture();
    medicine_callback(&mut runtime, 750);
    medicine_callback(&mut runtime, 1_750);
    runtime.main_loop_tick(1_750, &player, &[], &[]);
    runtime.stop(StopReason::UserRequested);
    runtime
        .start_at(2, runtime.revision, config(), 1_850)
        .unwrap();
    runtime.update_config(config()).unwrap();
    // Act
    medicine_callback(&mut runtime, 1_850);
    let early = runtime.main_loop_tick(1_850, &player, &[], &[]);
    medicine_callback(&mut runtime, 2_750);
    let count = runtime.take_main_loop_callback(2_750);
    // Assert
    assert!(early.is_empty());
    assert_eq!(count, Some(2));
}

#[test]
fn auto_open_preempts_pickup_and_roaming_only_while_on_normal_is_running() {
    // Arrange
    let (mut runtime, mut player) = fixture();
    let selection = super::super::auto_open::Selection {
        container: xlqy3_shared::models::ItemContainer::Bag,
        slot: 6,
        item_name: "小破包".into(),
        source_instance_id: 61,
    };
    player.package_to_open = Some(selection.clone());

    // Act
    let running = runtime.tick_admitted(1_750, &player, &[], &[], Some(1));
    runtime.stop(StopReason::UserRequested);
    let stopped = runtime.tick_admitted(2_750, &player, &[], &[], Some(2));

    // Assert
    assert!(matches!(
        running.as_slice(),
        [Intent::OpenPackage {
            run_id: 1,
            selection: actual,
            ..
        }] if actual == &selection
    ));
    assert!(stopped.is_empty());
}

#[test]
fn a_package_that_stays_closed_does_not_keep_the_assistant_from_its_work() {
    // Arrange
    let (mut runtime, mut player) = fixture();
    player.package_to_open = Some(super::super::auto_open::Selection {
        container: xlqy3_shared::models::ItemContainer::Bag,
        slot: 6,
        item_name: "小破包".into(),
        source_instance_id: 61,
    });
    let opens = |intents: &[Intent]| matches!(intents, [Intent::OpenPackage { .. }]);
    let first = runtime.tick_admitted(1_000, &player, &[], &[], Some(1));
    runtime.package_stayed_closed(1_000);

    // Act
    let next = runtime.tick_admitted(2_000, &player, &[], &[], Some(2));
    let later = runtime.tick_admitted(31_000, &player, &[], &[], Some(3));

    // Assert
    assert!(opens(&first));
    assert!(matches!(next.as_slice(), [Intent::NavigateToRoam { .. }]));
    assert!(opens(&later));
}

#[test]
fn efficiency_protection_preempts_auto_open_at_the_source_order_boundary() {
    // Arrange
    let (mut runtime, mut player) = fixture();
    runtime
        .update_config(Config {
            activities: vec![super::super::ActivityConfig {
                kind: super::super::ActivityKind::Combat,
                enabled: true,
                filter: Default::default(),
            }],
            attack_skills: Vec::new(),
            support_skills: Vec::new(),
        })
        .unwrap();
    player.efficiency.enabled = true;
    player.efficiency.interval_seconds = 0;
    player.random_charm = Some(super::super::item_use::Selection {
        container: xlqy3_shared::models::ItemContainer::Bag,
        slot: 1,
        item_name: "随机传送符".into(),
        source_instance_id: 11,
    });
    player.package_to_open = Some(super::super::item_use::Selection {
        container: xlqy3_shared::models::ItemContainer::Bag,
        slot: 2,
        item_name: "小破包".into(),
        source_instance_id: 21,
    });

    // Act
    let intents = runtime.tick_admitted(1_750, &player, &[], &[], Some(1));

    // Assert
    assert!(matches!(
        intents.as_slice(),
        [Intent::UseEfficiencyCharm { selection, .. }]
            if selection.item_name == "随机传送符"
    ));
}
