use super::*;
use crate::assistant::current_epoch;
use crate::assistant::{Config, Runtime, StopReason};

fn world() -> World {
    World::new(
        Default::default(),
        Default::default(),
        crate::passability::PassabilityMap::new(),
        Default::default(),
    )
}

fn player() -> PlayerState {
    PlayerState {
        name: "助手满包".into(),
        ..Default::default()
    }
}

fn started_runtime() -> Runtime {
    let mut runtime = Runtime::default();
    runtime
        .start_at(
            1,
            0,
            Config {
                activities: vec![],
                attack_skills: vec![],
                support_skills: vec![],
            },
            0,
        )
        .unwrap();
    runtime
}

#[test]
fn running_assistant_marks_the_receipt_context_running() {
    // Arrange
    let mut world = world();
    let mut player = player();
    world
        .assistant_runtimes
        .insert(player.name.clone(), started_runtime());

    // Act
    refresh_locked(&world, &mut player);

    // Assert
    assert!(player.inventory.source_receipt_context.assistant_running);
}

#[test]
fn stopped_or_missing_assistant_leaves_the_receipt_context_stopped() {
    // Arrange
    let mut world = world();
    let mut player = player();
    player.inventory.source_receipt_context.assistant_running = true;
    let mut runtime = started_runtime();
    runtime.stop(StopReason::UserRequested);
    world
        .assistant_runtimes
        .insert(player.name.clone(), runtime);

    // Act
    refresh_locked(&world, &mut player);

    // Assert
    assert!(!player.inventory.source_receipt_context.assistant_running);
}

#[test]
fn item_lock_is_mirrored_into_the_receipt_context() {
    // Arrange
    let world = world();
    let mut player = player();
    player.item_lock = true;

    // Act
    refresh_locked(&world, &mut player);

    // Assert
    assert!(player.inventory.source_receipt_context.item_lock);
}

#[test]
fn stopped_assistant_mirrors_its_stop_reason_and_a_running_one_has_none() {
    // Arrange
    let mut world = world();
    let mut player = player();
    let mut runtime = started_runtime();
    runtime.stop(StopReason::ManualOverride);
    world
        .assistant_runtimes
        .insert(player.name.clone(), runtime);
    let mut running_player = PlayerState {
        name: "助手运行".into(),
        ..Default::default()
    };
    world
        .assistant_runtimes
        .insert(running_player.name.clone(), started_runtime());

    // Act
    refresh_locked(&world, &mut player);
    refresh_locked(&world, &mut running_player);

    // Assert
    use xlqy3_shared::models::AssistantRuntimeStopReason as Reason;
    let stopped = player
        .inventory
        .source_receipt_context
        .assistant_stop_reason;
    let running = running_player
        .inventory
        .source_receipt_context
        .assistant_stop_reason;
    assert_eq!((stopped, running), (Reason::ManualOverride, Reason::None));
}

#[test]
fn steady_state_runtime_mutations_do_not_bump_epoch() {
    // Arrange
    let mut world = world();
    let mut runtime = started_runtime();
    runtime.take_main_loop_callback(0);
    world.assistant_runtimes.insert("稳态".into(), runtime);

    // Act: mutate runtime without changing running/stop_reason, and visit via entry()
    world
        .assistant_runtimes
        .get_mut("稳态")
        .unwrap()
        .take_main_loop_callback(100);
    world
        .assistant_runtimes
        .entry("空闲".into())
        .or_default()
        .take_main_loop_callback(100);
    let steady_bumped = world.assistant_runtimes.flush_epoch();

    // Stopping DOES change the receipt-context projection and must bump the epoch.
    let before_stop = current_epoch();
    world
        .assistant_runtimes
        .get_mut("稳态")
        .unwrap()
        .stop(StopReason::UserRequested);
    let stop_bumped = world.assistant_runtimes.flush_epoch();
    let after_stop = current_epoch();

    // Assert
    assert!(!steady_bumped);
    assert!(stop_bumped);
    assert!(after_stop > before_stop);
}
