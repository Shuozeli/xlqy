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

fn restarted_combat_a() -> (
    Runtime,
    PlayerObservation,
    TargetObservation,
    TargetObservation,
) {
    let (mut runtime, configured, actor, enemy_a, enemy_b) = pursuing_combat_a();
    runtime.stop(StopReason::UserRequested);
    runtime
        .start_at(8, runtime.revision, configured, 1_100)
        .unwrap();
    (runtime, actor, enemy_a, enemy_b)
}

#[test]
fn stopping_cancels_combat_route_without_forgetting_cached_name_or_attempts() {
    // Arrange: source Run() calls GetDownMount but does not ResetNpcName.
    let (mut runtime, _, _, enemy_a, _) = pursuing_combat_a();
    let navigation_id = runtime.pending_navigation_id.unwrap();
    let before_revision = runtime.revision;

    // Act
    let intents = runtime.stop(StopReason::UserRequested);

    // Assert: the old movement is revoked, but m_AttNpc/m_AttackCount survive.
    assert!(
        matches!(
            intents.as_slice(),
            [Intent::CancelNavigation { navigation_id: cancelled, .. },
             Intent::StateChanged { phase: Phase::Idle, .. }] if *cancelled == navigation_id
        ),
        "{intents:?}"
    );
    assert_eq!(runtime.pending_navigation_id, None);
    assert_eq!(runtime.pending_action_id, None);
    assert_eq!(runtime.revision, before_revision + 1);
    assert_eq!(
        runtime.target.as_ref().unwrap().entity_id,
        enemy_a.entity_id
    );
    assert_eq!(runtime.source_attempt_count, 7);
}

#[test]
fn starting_after_stop_keeps_cached_combat_name_but_not_old_navigation() {
    // Arrange
    let (mut runtime, configured, _, enemy_a, _) = pursuing_combat_a();
    runtime.stop(StopReason::UserRequested);
    let before_revision = runtime.revision;

    // Act
    let intents = runtime
        .start_at(8, before_revision, configured, 1_100)
        .unwrap();

    // Assert
    assert!(matches!(
        intents.as_slice(),
        [Intent::StateChanged {
            phase: Phase::Searching,
            ..
        }]
    ));
    assert_eq!((runtime.run_id, runtime.revision), (8, before_revision + 1));
    assert_eq!(runtime.pending_navigation_id, None);
    assert_eq!(runtime.pending_action_id, None);
    assert_eq!(
        runtime.target.as_ref().unwrap().entity_id,
        enemy_a.entity_id
    );
    assert_eq!(runtime.source_attempt_count, 7);
}

#[test]
fn next_callback_after_restart_pursues_cached_a_even_when_b_is_nearer() {
    // Arrange
    let (mut runtime, actor, enemy_a, enemy_b) = restarted_combat_a();

    // Act
    let intents = runtime.tick(2_000, &actor, &[enemy_b, enemy_a], &[]);

    // Assert
    assert!(
        matches!(
            intents.as_slice(),
            [Intent::NavigateToEntity { target_entity_id, .. }] if target_entity_id == "enemy-a"
        ),
        "{intents:?}"
    );
    assert_eq!(runtime.target.as_ref().unwrap().entity_id, "enemy-a");
    assert_eq!(runtime.source_attempt_count, 7);
}

#[test]
fn missing_cached_a_after_restart_does_not_acquire_b_this_callback() {
    // Arrange: FindName(A) must fail before GetNearestNpc may run again.
    let (mut runtime, actor, _, enemy_b) = restarted_combat_a();

    // Act
    let intents = runtime.tick(2_000, &actor, &[enemy_b], &[]);

    // Assert
    assert!(
        matches!(intents.as_slice(), [Intent::NavigateToRoam { .. }]),
        "{intents:?}"
    );
    assert!(runtime.target.is_none());
    assert_eq!(runtime.source_attempt_count, 7);
}

#[test]
fn callback_after_missing_cached_a_may_acquire_b() {
    // Arrange
    let (mut runtime, actor, _, enemy_b) = restarted_combat_a();
    runtime.tick(2_000, &actor, &[enemy_b.clone()], &[]);

    // Act
    let intents = runtime.tick(3_000, &actor, &[enemy_b], &[]);

    // Assert
    assert!(
        intents.iter().any(|intent| matches!(
            intent,
            Intent::NavigateToEntity { target_entity_id, .. } if target_entity_id == "enemy-b"
        )),
        "{intents:?}"
    );
    assert_eq!(runtime.target.as_ref().unwrap().entity_id, "enemy-b");
    assert_eq!(runtime.source_attempt_count, 0);
}

#[test]
fn same_display_name_on_a_new_entity_does_not_match_cached_source_name() {
    // Arrange: original m_Name is an opaque identity, distinct from
    // m_DispName. Web entity_id is that identity's production analogue.
    let (mut runtime, actor, _, _) = restarted_combat_a();
    let replacement = target("enemy-new", "强盗", TargetCapability::Enemy, 1_100);

    // Act
    let intents = runtime.tick(2_000, &actor, &[replacement], &[]);

    // Assert: this callback clears the missing identity; same visible label
    // cannot silently inherit its target lease or source attempt count.
    assert!(
        matches!(intents.as_slice(), [Intent::NavigateToRoam { .. }]),
        "{intents:?}"
    );
    assert!(runtime.target.is_none());
    assert_eq!(runtime.source_attempt_count, 7);
}

#[test]
fn new_entity_with_same_display_name_is_eligible_after_old_name_clears() {
    // Arrange
    let (mut runtime, actor, _, _) = restarted_combat_a();
    let replacement = target("enemy-new", "强盗", TargetCapability::Enemy, 1_100);
    runtime.tick(2_000, &actor, &[replacement.clone()], &[]);

    // Act
    let intents = runtime.tick(3_000, &actor, &[replacement], &[]);

    // Assert
    assert!(
        intents.iter().any(|intent| matches!(
            intent,
            Intent::NavigateToEntity { target_entity_id, .. } if target_entity_id == "enemy-new"
        )),
        "{intents:?}"
    );
    assert_eq!(runtime.target.as_ref().unwrap().entity_id, "enemy-new");
    assert_eq!(runtime.source_attempt_count, 0);
}

#[test]
fn stopped_cast_cannot_resume_as_an_action_in_the_new_run() {
    // Arrange: an in-flight attack command is a transient action, unlike the
    // source cached NPC name and attempt count.
    let configured = config(vec![activity(ActivityKind::Combat)]);
    let mut runtime = running(configured.clone());
    let actor = player();
    let enemy_a = target("enemy-a", "强盗", TargetCapability::Enemy, 1_010);
    let first = runtime.tick(1_000, &actor, &[enemy_a], &[skill("fire", 100)]);
    let [Intent::UseSkill { action_id, .. }] = first.as_slice() else {
        panic!("expected attack action: {first:?}");
    };
    let old_action_id = *action_id;
    runtime.source_attempt_count = 7;
    runtime.stop(StopReason::UserRequested);
    runtime
        .start_at(8, runtime.revision, configured, 1_100)
        .unwrap();

    // Act
    runtime.action_resolved(old_action_id, true, true, 1_200);

    // Assert
    assert_eq!(runtime.pending_action_id, None);
    assert_eq!(runtime.target.as_ref().unwrap().entity_id, "enemy-a");
    assert_eq!(runtime.source_attempt_count, 7);
}

fn resource_restart_preserves_cached_name(
    kind: ActivityKind,
    capability: TargetCapability,
    attempts: u8,
) {
    // Arrange: source Run() does not clear m_GetNpc/m_DigNpc/m_PeelNpc.
    let configured = config(vec![activity(kind)]);
    let mut runtime = running(configured.clone());
    let actor = player();
    let resource_a = target("resource-a", "资源甲", capability, 1_600);
    let first = runtime.tick(1_000, &actor, &[resource_a], &[]);
    assert!(matches!(
        first.as_slice(),
        [Intent::NavigateToEntity { .. }]
    ));
    runtime.source_attempt_count = attempts;
    runtime.stop(StopReason::UserRequested);

    // Act
    let intents = runtime
        .start_at(8, runtime.revision, configured, 1_100)
        .unwrap();

    // Assert
    assert!(matches!(
        intents.as_slice(),
        [Intent::StateChanged {
            phase: Phase::Searching,
            ..
        }]
    ));
    assert_eq!(runtime.target.as_ref().unwrap().entity_id, "resource-a");
    assert_eq!(runtime.source_attempt_count, attempts);
    assert_eq!(runtime.pending_navigation_id, None);
}

#[test]
fn gather_cache_survives_stop_start_without_old_route() {
    resource_restart_preserves_cached_name(ActivityKind::Gather, TargetCapability::GatherNode, 2);
}

#[test]
fn mine_cache_survives_stop_start_without_old_route() {
    resource_restart_preserves_cached_name(ActivityKind::Mine, TargetCapability::MineNode, 3);
}

#[test]
fn skin_cache_survives_stop_start_without_old_route() {
    resource_restart_preserves_cached_name(
        ActivityKind::Skin,
        TargetCapability::SkinnableCorpse,
        1,
    );
}

#[test]
fn manual_override_retains_its_web_only_cache_reset_policy() {
    // Arrange: generic manual override has no source Run() counterpart.
    let (mut runtime, _, _, _, _) = pursuing_combat_a();

    // Act
    runtime.stop(StopReason::ManualOverride);

    // Assert
    assert_eq!(runtime.phase, Phase::Idle);
    assert!(runtime.target.is_none());
    assert_eq!(runtime.source_attempt_count, 0);
    assert_eq!(runtime.pending_navigation_id, None);
}

#[test]
fn user_restart_keeps_deleted_enemy_hidden_from_target_selection() {
    // Arrange: ignored IDs stand in for source Npc->Delete(), which Run()
    // does not reverse or repopulate into the client NPC list.
    let configured = config(vec![activity(ActivityKind::Combat)]);
    let mut runtime = running(configured.clone());
    runtime.ignored_combat_targets.insert("enemy-a".into());
    runtime.stop(StopReason::UserRequested);
    runtime
        .start_at(8, runtime.revision, configured, 1_100)
        .unwrap();
    let actor = player();
    let enemy_a = target("enemy-a", "强盗", TargetCapability::Enemy, 1_100);
    let enemy_b = target("enemy-b", "山狼", TargetCapability::Enemy, 1_600);

    // Act
    let intents = runtime.tick(2_000, &actor, &[enemy_a, enemy_b], &[]);

    // Assert
    assert!(matches!(
        intents.as_slice(),
        [Intent::NavigateToEntity { target_entity_id, .. }] if target_entity_id == "enemy-b"
    ));
    assert!(runtime.ignored_combat_targets.contains("enemy-a"));
}

#[test]
fn user_restart_keeps_parked_resource_name_while_chasing_enemy() {
    // Arrange: AutoGet's cached name survives its combat deferral and Run().
    let configured = config(vec![
        activity(ActivityKind::Gather),
        activity(ActivityKind::Combat),
    ]);
    let mut runtime = running(configured.clone());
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
    runtime.stop(StopReason::UserRequested);

    // Act
    runtime
        .start_at(8, runtime.revision, configured, 2_100)
        .unwrap();

    // Assert
    assert_eq!(runtime.target.as_ref().unwrap().entity_id, "enemy-b");
    assert_eq!(
        runtime.resource_resume_target.as_ref().unwrap().entity_id,
        "resource-a"
    );
    assert_eq!(runtime.pending_navigation_id, None);
}

#[test]
fn user_restart_keeps_parked_combat_name_during_pickup() {
    // Arrange: AutoPickItem does not clear AutoAttack's cached m_AttNpc.
    let configured = config(vec![
        activity(ActivityKind::Pickup),
        activity(ActivityKind::Combat),
    ]);
    let mut runtime = running(configured.clone());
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
    runtime.stop(StopReason::UserRequested);

    // Act
    runtime
        .start_at(8, runtime.revision, configured, 2_100)
        .unwrap();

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
}
