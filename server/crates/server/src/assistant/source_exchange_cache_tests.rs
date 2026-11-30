use super::*;

fn pursuing_combat_a() -> (
    Runtime,
    Config,
    PlayerObservation,
    TargetObservation,
    TargetObservation,
) {
    let configured = config(vec![activity(ActivityKind::Combat)]);
    let mut runtime = running(configured.clone());
    let actor = player();
    let enemy_a = target("enemy-a", "强盗", TargetCapability::Enemy, 1_600);
    let enemy_b = target("enemy-b", "山狼", TargetCapability::Enemy, 1_100);
    let first = runtime.tick(1_000, &actor, &[enemy_a.clone()], &[]);
    assert!(matches!(
        first.as_slice(),
        [Intent::NavigateToEntity { target_entity_id, .. }] if target_entity_id == "enemy-a"
    ));
    runtime.source_attempt_count = 7;
    (runtime, configured, actor, enemy_a, enemy_b)
}

#[test]
fn active_origin_exchange_entry_keeps_cached_a_and_attempts_but_not_runtime_route() {
    // Arrange: Button5Click changes m_State without ResetNpcName.
    let (mut runtime, _, _, _, _) = pursuing_combat_a();
    assert!(runtime.pending_navigation_id.is_some());
    let before_revision = runtime.revision;

    // Act
    runtime.enter_exchange(7, 1_100);

    // Assert: the session may retain the physical DoRun independently; this
    // runtime must not resume its old correlated chase/action on normal mode.
    assert_eq!(runtime.phase, Phase::Exchanging);
    assert!(runtime.run_checkbox_checked);
    assert_eq!((runtime.run_id, runtime.revision), (7, before_revision + 1));
    assert_eq!(runtime.target.as_ref().unwrap().entity_id, "enemy-a");
    assert_eq!(runtime.source_attempt_count, 7);
    assert_eq!(runtime.pending_navigation_id, None);
    assert_eq!(runtime.pending_action_id, None);
    assert_eq!(runtime.pending_preparation, None);
}

#[test]
fn active_origin_exchange_completion_then_next_run_pursues_a_over_nearer_b() {
    // Arrange: Button6Click ends exchange, leaving RunCheck checked; uncheck
    // then check again to enter source normal mode.
    let (mut runtime, configured, actor, enemy_a, enemy_b) = pursuing_combat_a();
    runtime.enter_exchange(7, 1_100);
    assert!(runtime.finish_exchange());
    runtime.stop(StopReason::UserRequested);
    runtime
        .start_at(8, runtime.revision, configured, 1_200)
        .unwrap();

    // Act
    let intents = runtime.tick(2_000, &actor, &[enemy_b, enemy_a], &[]);

    // Assert
    assert!(matches!(
        intents.as_slice(),
        [Intent::NavigateToEntity { target_entity_id, .. }] if target_entity_id == "enemy-a"
    ));
    assert_eq!(runtime.target.as_ref().unwrap().entity_id, "enemy-a");
    assert_eq!(runtime.source_attempt_count, 7);
}

#[test]
fn idle_origin_exchange_entry_keeps_stopped_combat_name_and_attempts() {
    // Arrange: Run() was unchecked, retaining m_AttNpc and m_AttackCount.
    let (mut runtime, _, _, _, _) = pursuing_combat_a();
    runtime.stop(StopReason::UserRequested);
    let before_revision = runtime.revision;

    // Act
    runtime.enter_exchange(8, 1_100);

    // Assert
    assert_eq!(runtime.phase, Phase::Exchanging);
    assert!(!runtime.run_checkbox_checked);
    assert_eq!((runtime.run_id, runtime.revision), (8, before_revision + 1));
    assert_eq!(runtime.target.as_ref().unwrap().entity_id, "enemy-a");
    assert_eq!(runtime.source_attempt_count, 7);
    assert_eq!(runtime.pending_navigation_id, None);
}

#[test]
fn idle_origin_run_switch_keeps_cached_name_present_during_exchange() {
    // Arrange: isolate RunCheckClick's in-place exchange transition from
    // Button5Click's entry behavior; the source cached name is still A.
    let (mut runtime, configured, _, _, _) = pursuing_combat_a();
    runtime.stop(StopReason::UserRequested);
    let cached_a = runtime.target.clone();
    runtime.enter_exchange(8, 1_100);
    runtime.target = cached_a;
    let before_revision = runtime.revision;

    // Act
    runtime.switch_exchange_to_normal(configured);

    // Assert
    assert_eq!(runtime.phase, Phase::Searching);
    assert!(runtime.run_checkbox_checked);
    assert_eq!((runtime.run_id, runtime.revision), (8, before_revision + 1));
    assert_eq!(runtime.target.as_ref().unwrap().entity_id, "enemy-a");
    assert_eq!(runtime.source_attempt_count, 7);
    assert_eq!(runtime.pending_navigation_id, None);
}

#[test]
fn idle_origin_run_switch_next_callback_pursues_a_over_nearer_b() {
    // Arrange: Button5Click from stopped, then RunCheckClick while emSwapItem.
    let (mut runtime, configured, actor, enemy_a, enemy_b) = pursuing_combat_a();
    runtime.stop(StopReason::UserRequested);
    runtime.enter_exchange(8, 1_100);
    runtime.switch_exchange_to_normal(configured);

    // Act
    let intents = runtime.tick(2_000, &actor, &[enemy_b, enemy_a], &[]);

    // Assert
    assert!(matches!(
        intents.as_slice(),
        [Intent::NavigateToEntity { target_entity_id, .. }] if target_entity_id == "enemy-a"
    ));
    assert_eq!(runtime.source_attempt_count, 7);
}

#[test]
fn idle_origin_exchange_completion_then_start_pursues_a_over_nearer_b() {
    // Arrange: Button6Click/OnSwapItem stop the idle-origin exchange without
    // clearing the source name; the next checked Run starts a new Web run.
    let (mut runtime, configured, actor, enemy_a, enemy_b) = pursuing_combat_a();
    runtime.stop(StopReason::UserRequested);
    runtime.enter_exchange(8, 1_100);
    assert!(runtime.finish_exchange());
    runtime
        .start_at(9, runtime.revision, configured, 1_200)
        .unwrap();

    // Act
    let intents = runtime.tick(2_000, &actor, &[enemy_b, enemy_a], &[]);

    // Assert
    assert!(matches!(
        intents.as_slice(),
        [Intent::NavigateToEntity { target_entity_id, .. }] if target_entity_id == "enemy-a"
    ));
    assert_eq!(runtime.source_attempt_count, 7);
}

#[test]
fn exchange_entry_invalidates_old_action_correlation_without_forgetting_combat_name() {
    // Arrange
    let configured = config(vec![activity(ActivityKind::Combat)]);
    let mut runtime = running(configured);
    let actor = player();
    let enemy_a = target("enemy-a", "强盗", TargetCapability::Enemy, 1_010);
    let first = runtime.tick(1_000, &actor, &[enemy_a], &[skill("fire", 100)]);
    assert!(matches!(first.as_slice(), [Intent::UseSkill { .. }]));
    assert!(runtime.pending_action_id.is_some());
    runtime.source_attempt_count = 7;

    // Act
    runtime.enter_exchange(7, 1_100);

    // Assert
    assert_eq!(runtime.phase, Phase::Exchanging);
    assert_eq!(runtime.target.as_ref().unwrap().entity_id, "enemy-a");
    assert_eq!(runtime.source_attempt_count, 7);
    assert_eq!(runtime.pending_action_id, None);
    assert_eq!(runtime.pending_navigation_id, None);
}

#[test]
fn exchange_entry_keeps_parked_resource_name_and_shared_attempts() {
    // Arrange: AutoGet's m_GetNpc persists while counterattack pursues B.
    let configured = config(vec![
        activity(ActivityKind::Gather),
        activity(ActivityKind::Combat),
    ]);
    let mut runtime = running(configured);
    let actor = player();
    let resource_a = target("resource-a", "资源甲", TargetCapability::GatherNode, 1_600);
    let mut enemy_b = target("enemy-b", "山狼", TargetCapability::Enemy, 1_050);
    enemy_b.targets_player = true;
    runtime.tick(1_000, &actor, &[resource_a.clone()], &[]);
    runtime.tick(2_000, &actor, &[resource_a, enemy_b], &[]);
    assert_eq!(runtime.target.as_ref().unwrap().entity_id, "enemy-b");
    assert_eq!(
        runtime.resource_resume_target.as_ref().unwrap().entity_id,
        "resource-a"
    );
    runtime.source_attempt_count = 4;

    // Act
    runtime.enter_exchange(7, 2_100);

    // Assert
    assert_eq!(runtime.target.as_ref().unwrap().entity_id, "enemy-b");
    assert_eq!(
        runtime.resource_resume_target.as_ref().unwrap().entity_id,
        "resource-a"
    );
    assert_eq!(runtime.source_attempt_count, 4);
    assert_eq!(runtime.pending_navigation_id, None);
}

#[test]
fn exchange_entry_keeps_parked_combat_name_during_pickup() {
    // Arrange: AutoPickItem does not clear m_AttNpc.
    let configured = config(vec![
        activity(ActivityKind::Pickup),
        activity(ActivityKind::Combat),
    ]);
    let mut runtime = running(configured);
    let actor = player();
    let enemy_a = target("enemy-a", "强盗", TargetCapability::Enemy, 1_600);
    let item_b = target("item-b", "物品乙", TargetCapability::PickupItem, 1_100);
    runtime.tick(1_000, &actor, &[enemy_a.clone()], &[]);
    runtime.tick(2_000, &actor, &[enemy_a, item_b], &[]);
    assert_eq!(runtime.target.as_ref().unwrap().entity_id, "item-b");
    assert_eq!(
        runtime
            .pickup_resume_combat_target
            .as_ref()
            .unwrap()
            .entity_id,
        "enemy-a"
    );

    // Act
    runtime.enter_exchange(7, 2_100);

    // Assert
    assert_eq!(
        runtime
            .pickup_resume_combat_target
            .as_ref()
            .unwrap()
            .entity_id,
        "enemy-a"
    );
    assert_eq!(runtime.pending_navigation_id, None);
    assert_eq!(runtime.pending_action_id, None);
}

#[test]
fn exchange_entry_does_not_restore_source_deleted_enemy() {
    // Arrange: source Npc->Delete() remains absent from the client's NPC list.
    let configured = config(vec![activity(ActivityKind::Combat)]);
    let mut runtime = running(configured);
    runtime.ignored_combat_targets.insert("enemy-a".into());

    // Act
    runtime.enter_exchange(7, 1_100);

    // Assert
    assert!(runtime.ignored_combat_targets.contains("enemy-a"));
}
