use super::*;

fn combat() -> (Runtime, Vec<TargetObservation>, Vec<SkillObservation>) {
    (
        running(config(vec![activity(ActivityKind::Combat)])),
        vec![target("enemy", "强盗", TargetCapability::Enemy, 1_010)],
        vec![skill("fire", 100)],
    )
}

fn cached_combat_target_a_with_b_visible() -> (
    Runtime,
    PlayerObservation,
    TargetObservation,
    [SkillObservation; 1],
) {
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    runtime.target = Some(TargetLease {
        entity_id: "enemy-a".into(),
        activity: ActivityKind::Combat,
        acquired_at_ms: 0,
        last_observed_at_ms: 0,
    });
    let mut actor = player();
    actor.has_living_companions = true;
    let enemy_b = target("enemy-b", "山狼", TargetCapability::Enemy, 1_010);
    let skills = [skill("fire", 100)];
    (runtime, actor, enemy_b, skills)
}

fn targets_enemy_b(intent: &Intent) -> bool {
    match intent {
        Intent::NavigateToEntity {
            target_entity_id, ..
        }
        | Intent::UseSkill {
            target_entity_id, ..
        } => target_entity_id == "enemy-b",
        Intent::CoordinateCompanions { token } => token.target_entity_id == "enemy-b",
        Intent::PrepareCombat { token } => token.target_entity_id == "enemy-b",
        _ => false,
    }
}

#[test]
fn lost_cached_combat_target_does_not_acquire_visible_enemy_this_callback() {
    // Arrange: AutoAttack still remembers A by name, but only B remains in
    // the source map list. Earlier OnNormal branches are disabled.
    let (mut runtime, actor, enemy_b, skills) = cached_combat_target_a_with_b_visible();

    // Act: source FindName(A) fails in AutoAttack, which clears A and falls
    // through to RandomMove without calling GetNearestNpc again this callback.
    let first = runtime.tick(1_000, &actor, &[enemy_b], &skills);

    // Assert: a roam request may fail later if its random point is invalid,
    // but B must not receive a combat intent in this source callback.
    assert!(runtime.target.is_none(), "{first:?}");
    assert!(!first.iter().any(targets_enemy_b), "{first:?}");
    assert!(matches!(first.as_slice(), [Intent::NavigateToRoam { .. }]));
}

#[test]
fn lost_cached_combat_target_acquires_visible_enemy_on_next_callback() {
    // Arrange: the first callback clears A and requests RandomMove. Its
    // requested random point need not have been accepted by navigation.
    let (mut runtime, actor, enemy_b, skills) = cached_combat_target_a_with_b_visible();
    runtime.tick(1_000, &actor, &[enemy_b.clone()], &skills);

    // Act: only the next admitted MainLoop may search for a new attack name.
    let second = runtime.tick(2_000, &actor, &[enemy_b], &skills);

    // Assert
    assert_eq!(
        runtime
            .target
            .as_ref()
            .map(|lease| lease.entity_id.as_str()),
        Some("enemy-b")
    );
    assert!(second.iter().any(targets_enemy_b), "{second:?}");
}

#[test]
fn rejected_zero_interval_skill_waits_for_next_decision_second() {
    // Arrange
    let (mut runtime, targets, skills) = combat();
    runtime.tick(1_000, &player(), &targets, &skills);
    runtime.action_resolved(runtime.pending_action_id.unwrap(), false, false, 1_050);
    // Act
    let early = runtime.tick(1_100, &player(), &targets, &skills);
    // Assert
    assert!(early.is_empty(), "{early:?}");
    assert!(runtime.pending_action_id.is_none());
    let due = runtime.tick(2_000, &player(), &targets, &skills);
    assert!(matches!(due.as_slice(), [Intent::UseSkill { .. }]));
}

#[test]
fn completed_cast_resumes_on_next_loop_without_an_extra_recovery_second() {
    // Arrange
    let (mut runtime, targets, skills) = combat();
    runtime.tick(1_000, &player(), &targets, &skills);
    runtime.action_resolved(runtime.pending_action_id.unwrap(), true, true, 1_900);
    assert!(runtime.pending_action_id.is_none());
    // Act
    let due = runtime.tick(2_000, &player(), &targets, &skills);
    // Assert
    assert!(
        matches!(due.as_slice(), [Intent::UseSkill { .. }]),
        "{due:?}"
    );
}

#[test]
fn pending_cast_at_second_boundary_does_not_grant_a_late_extra_decision() {
    // Arrange
    let (mut runtime, targets, skills) = combat();
    runtime.tick(1_000, &player(), &targets, &skills);
    assert!(runtime.tick(2_000, &player(), &targets, &skills).is_empty());
    runtime.action_resolved(runtime.pending_action_id.unwrap(), true, true, 2_050);
    // Act
    let early = runtime.tick(2_100, &player(), &targets, &skills);
    // Assert
    assert!(early.is_empty());
    let due = runtime.tick(3_000, &player(), &targets, &skills);
    assert!(
        matches!(due.as_slice(), [Intent::UseSkill { .. }]),
        "{due:?}"
    );
}

#[test]
fn unavailable_skill_does_not_emit_status_on_every_navigation_tick() {
    // Arrange
    let (mut runtime, targets, _) = combat();
    assert!(!runtime.tick(1_000, &player(), &targets, &[]).is_empty());
    // Act
    let between: Vec<_> = (1_100..2_000)
        .step_by(100)
        .flat_map(|now| runtime.tick(now, &player(), &targets, &[]))
        .collect();
    // Assert
    assert!(between.is_empty(), "{between:?}");
}

#[test]
fn updating_config_cannot_reset_the_decision_clock() {
    // Arrange
    let (mut runtime, targets, skills) = combat();
    runtime.tick(1_000, &player(), &targets, &skills);
    runtime.action_resolved(runtime.pending_action_id.unwrap(), true, true, 1_050);
    runtime
        .update_config(config(vec![activity(ActivityKind::Combat)]))
        .unwrap();
    // Act
    let early = runtime.tick(1_100, &player(), &targets, &skills);
    // Assert
    assert!(early.is_empty(), "{early:?}");
    assert!(matches!(
        runtime.tick(2_000, &player(), &targets, &skills).as_slice(),
        [Intent::UseSkill { .. }]
    ));
}

#[test]
fn applying_changed_filter_preserves_cached_enemy_navigation_and_attempts() {
    // Arrange: source AutoAttack has cached A while B is nearer. A changed
    // filter applies to new acquisitions, not the existing m_AttNpc name.
    let configured = config(vec![activity(ActivityKind::Combat)]);
    let mut runtime = running(configured.clone());
    let actor = player();
    let enemy_a = target("enemy-a", "强盗", TargetCapability::Enemy, 1_600);
    let first = runtime.tick(1_000, &actor, &[enemy_a.clone()], &[]);
    assert!(matches!(
        first.as_slice(),
        [Intent::NavigateToEntity { target_entity_id, .. }] if target_entity_id == "enemy-a"
    ));
    runtime.source_attempt_count = 7;
    let navigation_id = runtime.pending_navigation_id;
    let before = (runtime.run_id, runtime.revision, runtime.phase);
    let mut edited = configured;
    edited.activities[0].filter.name_filter_enabled = Some(true);
    edited.activities[0].filter.include_exact_names = vec!["山狼".into()];

    // Act: Button4Click applies settings without invoking Run or ResetNpcName.
    let apply_intents = runtime.update_config(edited).unwrap();

    // Assert: a live route and cached target survive Apply, even when the
    // decision config changes.
    assert!(apply_intents.is_empty(), "{apply_intents:?}");
    assert_eq!((runtime.run_id, runtime.revision, runtime.phase), before);
    assert_eq!(runtime.pending_navigation_id, navigation_id);
    assert_eq!(runtime.source_attempt_count, 7);
    assert_eq!(runtime.target.as_ref().unwrap().entity_id, "enemy-a");
}

#[test]
fn applying_config_while_stopped_preserves_cached_enemy_and_attempts() {
    // Arrange: source Button4Click applies settings even when Run is unchecked;
    // it does not call ResetNpcName or reset m_AttackCount.
    let configured = config(vec![activity(ActivityKind::Combat)]);
    let mut runtime = running(configured.clone());
    let actor = player();
    let enemy_a = target("enemy-a", "强盗", TargetCapability::Enemy, 1_600);
    runtime.tick(1_000, &actor, &[enemy_a], &[]);
    runtime.source_attempt_count = 7;
    runtime.stop(StopReason::UserRequested);
    let before_revision = runtime.revision;
    let mut edited = configured;
    edited.activities[0].filter.name_filter_enabled = Some(true);
    edited.activities[0].filter.include_exact_names = vec!["山狼".into()];

    // Act
    let intents = runtime.update_config(edited).unwrap();

    // Assert: only the settings change; the stopped source cache survives.
    assert!(intents.is_empty());
    assert_eq!(runtime.phase, Phase::Idle);
    assert_eq!(runtime.revision, before_revision);
    assert_eq!(runtime.target.as_ref().unwrap().entity_id, "enemy-a");
    assert_eq!(runtime.source_attempt_count, 7);
}

#[test]
fn applying_config_while_stopped_preserves_source_deleted_npc_exclusions() {
    // Arrange: Npc->Delete exclusions are source runtime memory, not a form
    // configuration field, and Run() does not reset them.
    let configured = config(vec![activity(ActivityKind::Combat)]);
    let mut runtime = running(configured.clone());
    runtime
        .ignored_combat_targets
        .insert("enemy-ignored".into());
    runtime.stop(StopReason::UserRequested);

    // Act
    let intents = runtime.update_config(configured).unwrap();

    // Assert
    assert!(intents.is_empty());
    assert!(runtime.ignored_combat_targets.contains("enemy-ignored"));
}

#[test]
fn changed_filter_apply_still_drives_cached_enemy_on_next_callback() {
    // Arrange: A remains cached even though the newly applied filter names
    // only the nearer B. Source AutoAttack filters only new acquisitions.
    let configured = config(vec![activity(ActivityKind::Combat)]);
    let mut runtime = running(configured.clone());
    let actor = player();
    let enemy_a = target("enemy-a", "强盗", TargetCapability::Enemy, 1_600);
    let enemy_b = target("enemy-b", "山狼", TargetCapability::Enemy, 1_100);
    runtime.tick(1_000, &actor, &[enemy_a.clone()], &[]);
    let mut edited = configured;
    edited.activities[0].filter.name_filter_enabled = Some(true);
    edited.activities[0].filter.include_exact_names = vec!["山狼".into()];
    runtime.update_config(edited).unwrap();

    // Act
    let next = runtime.tick(2_000, &actor, &[enemy_b, enemy_a], &[]);

    // Assert
    assert!(
        next.iter().any(|intent| matches!(
            intent,
            Intent::NavigateToEntity { target_entity_id, .. } if target_entity_id == "enemy-a"
        )),
        "{next:?}"
    );
    assert!(!next.iter().any(targets_enemy_b), "{next:?}");
}

#[test]
fn disabling_combat_skips_its_cached_enemy_on_the_next_callback() {
    // Arrange: Button4Click keeps the cached name, but AutoAttack checks the
    // updated activity switch before using that name on a later OnNormal.
    let configured = config(vec![activity(ActivityKind::Combat)]);
    let mut runtime = running(configured.clone());
    let actor = player();
    let enemy_a = target("enemy-a", "强盗", TargetCapability::Enemy, 1_600);
    let first = runtime.tick(1_000, &actor, &[enemy_a.clone()], &[]);
    assert!(matches!(
        first.as_slice(),
        [Intent::NavigateToEntity { .. }]
    ));
    runtime.source_attempt_count = 7;
    let mut disabled = configured;
    disabled.activities[0].enabled = false;
    assert!(runtime.update_config(disabled).unwrap().is_empty());

    // Act
    let next = runtime.tick(2_000, &actor, &[enemy_a], &[]);

    // Assert: RandomMove replaces pursuit only on this callback; the source
    // combat cache and attempt count remain available if Combat is re-enabled.
    assert!(
        next.iter()
            .any(|intent| matches!(intent, Intent::NavigateToRoam { .. })),
        "{next:?}"
    );
    assert!(
        !next.iter().any(|intent| matches!(
            intent,
            Intent::NavigateToEntity {
                activity: ActivityKind::Combat,
                ..
            }
        )),
        "{next:?}"
    );
    assert_eq!(runtime.target.as_ref().unwrap().entity_id, "enemy-a");
    assert_eq!(runtime.source_attempt_count, 7);
}

#[test]
fn stopping_and_restarting_cannot_reset_the_decision_clock() {
    // Arrange
    let (mut runtime, targets, skills) = combat();
    runtime.tick(1_000, &player(), &targets, &skills);
    runtime.stop(StopReason::UserRequested);
    runtime
        .start_at(
            8,
            runtime.revision,
            config(vec![activity(ActivityKind::Combat)]),
            1_050,
        )
        .unwrap();
    // Act
    let early = runtime.tick(1_100, &player(), &targets, &skills);
    // Assert
    assert!(early.is_empty(), "{early:?}");
    assert!(matches!(
        runtime.tick(2_000, &player(), &targets, &skills).as_slice(),
        [Intent::UseSkill { .. }]
    ));
}

#[test]
fn clock_rewind_cannot_replay_an_older_decision() {
    // Arrange
    let (mut runtime, targets, skills) = combat();
    runtime.tick(5_000, &player(), &targets, &skills);
    runtime.action_resolved(runtime.pending_action_id.unwrap(), false, false, 5_010);
    // Act
    let replay = runtime.tick(1_000, &player(), &targets, &skills);
    // Assert
    assert!(replay.is_empty(), "{replay:?}");
    assert!(runtime.tick(5_999, &player(), &targets, &skills).is_empty());
    assert!(matches!(
        runtime.tick(6_000, &player(), &targets, &skills).as_slice(),
        [Intent::UseSkill { .. }]
    ));
}

#[test]
fn clock_jump_admits_one_action_without_catch_up_burst() {
    // Arrange
    let (mut runtime, targets, skills) = combat();
    runtime.tick(1_000, &player(), &targets, &skills);
    runtime.action_resolved(runtime.pending_action_id.unwrap(), false, false, 1_010);
    // Act
    let jumped = runtime.tick(100_000, &player(), &targets, &skills);
    // Assert
    assert!(matches!(jumped.as_slice(), [Intent::UseSkill { .. }]));
    runtime.action_resolved(runtime.pending_action_id.unwrap(), false, false, 100_000);
    assert!(runtime
        .tick(100_000, &player(), &targets, &skills)
        .is_empty());
    assert!(runtime
        .tick(100_100, &player(), &targets, &skills)
        .is_empty());
}
