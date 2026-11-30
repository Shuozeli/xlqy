use super::super::*;
use crate::assistant::{Config as ActivityConfig, Runtime, StopReason};
use xlqy3_shared::models::{Inventory, ItemSlot};

#[test]
fn start_stop_and_config_updates_preserve_medicine_phase_and_idle_use() {
    // Arrange
    let mut runtime = Runtime::default();
    let activity = ActivityConfig {
        activities: vec![],
        attack_skills: vec![],
        support_skills: vec![],
    };
    let config = Config {
        enabled: true,
        life: Rule {
            enabled: true,
            item_name: "小还丹".into(),
            ..Rule::default()
        },
        ..Config::default()
    };
    let actor = Observation {
        life: Vitals {
            current: 1,
            maximum: 100,
        },
        ..Observation::default()
    };
    let mut inventory = Inventory::default();
    inventory.bag[0] = Some(ItemSlot {
        name: "小还丹".into(),
        quantity: 2,
        ..ItemSlot::default()
    });
    let mut decisions = Vec::new();
    // Act: source MainLoop keeps running independently of Run/Stop and Apply.
    decisions.push(runtime.medicine_tick(0, &config, &actor, &inventory));
    decisions.push(runtime.medicine_tick(1_000, &config, &actor, &inventory));
    runtime.start_at(1, 0, activity.clone(), 1_100).unwrap();
    runtime.update_config(activity).unwrap();
    runtime.stop(StopReason::UserRequested);
    decisions.push(runtime.medicine_tick(2_000, &config, &actor, &inventory));
    decisions.push(runtime.medicine_tick(2_100, &config, &actor, &inventory));
    // Assert
    assert_eq!(decisions[0], None);
    assert_eq!(
        decisions[1],
        Some(Decision::WaitingForInterval(Resource::Life))
    );
    assert!(matches!(decisions[2], Some(Decision::Use(..))));
    assert_eq!(decisions[3], None);
    assert_eq!(runtime.phase, crate::assistant::Phase::Idle);
}

#[test]
fn dead_callbacks_advance_phase_without_using_items_or_resetting_after_revival() {
    // Arrange
    let mut runtime = Runtime::default();
    let config = Config {
        enabled: true,
        life: Rule {
            enabled: true,
            ..Rule::default()
        },
        ..Config::default()
    };
    let mut actor = Observation {
        dead: true,
        ..Observation::default()
    };
    let inventory = Inventory::default();
    runtime.medicine_tick(0, &config, &actor, &inventory);
    // Act
    let dead = runtime.medicine_tick(1_000, &config, &actor, &inventory);
    actor.dead = false;
    let revived = runtime.medicine_tick(2_000, &config, &actor, &inventory);
    // Assert
    assert_eq!(dead, Some(Decision::Dead));
    assert_eq!(revived, Some(Decision::Healthy));
}

#[test]
fn charm_wait_blocks_six_callbacks_including_the_attempt_and_survives_subsecond_ticks() {
    // Arrange
    let mut runtime = Runtime::default();
    runtime
        .start_at(
            1,
            0,
            ActivityConfig {
                activities: vec![],
                attack_skills: vec![],
                support_skills: vec![],
            },
            0,
        )
        .unwrap();
    runtime.begin_charm_use();
    let mut blocked = Vec::new();
    // Act: AutoEatItem precedes OnUseItem in the attempt's own callback.
    for _ in 0..7 {
        runtime.finish_medicine_callback(false);
        blocked.push(runtime.medicine_blocks_decision);
    }
    // Assert
    assert_eq!(blocked, [true, true, true, true, true, true, false]);
    assert_eq!(runtime.medicine_wait_ticks, 0);
}

#[test]
fn restart_clears_charm_state_but_preserves_source_attempt_statistics() {
    // Arrange
    let mut runtime = Runtime::default();
    let activity = ActivityConfig {
        activities: vec![],
        attack_skills: vec![],
        support_skills: vec![],
    };
    runtime.start_at(1, 0, activity.clone(), 0).unwrap();
    runtime.begin_charm_use();
    runtime.record_item_use_attempt("测试符");
    runtime.finish_medicine_callback(false);
    // Act
    runtime.stop(StopReason::UserRequested);
    runtime
        .start_at(2, runtime.revision, activity, 2_000)
        .unwrap();
    // Assert: Run resets m_State, not the original IniFile use counters.
    assert!(!runtime.medicine_blocks_decision);
    assert_eq!(runtime.medicine_wait_ticks, 0);
    assert_eq!(runtime.item_use_attempts["测试符"], 1);
    assert!(
        runtime.statistics.items_consumed.is_empty(),
        "attempts are not consumption"
    );
}

#[test]
fn dead_or_stopped_callbacks_do_not_advance_the_charm_wait_state() {
    // Arrange
    let mut runtime = Runtime::default();
    runtime.begin_charm_use();
    // Act
    runtime.finish_medicine_callback(false);
    runtime.finish_medicine_callback(true);
    // Assert
    assert_eq!(runtime.medicine_wait_ticks, 6);
    assert!(!runtime.medicine_blocks_decision);
}
