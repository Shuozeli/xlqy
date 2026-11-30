use super::*;

fn timed_config() -> Config {
    let mut value = config(vec![activity(ActivityKind::Combat)]);
    value.attack_skills[0].min_interval_ms = 3_000;
    value
}

#[test]
fn same_skill_in_two_slots_has_two_independent_replay_timers() {
    // Arrange
    let mut configured = timed_config();
    configured
        .attack_skills
        .push(configured.attack_skills[0].clone());
    let mut runtime = running(configured);
    let targets = [target("enemy", "强盗", TargetCapability::Enemy, 1_010)];
    let skill = skill("fire", 100);
    runtime.tick(1, &player(), &targets, &[skill.clone()]);
    runtime.action_resolved(runtime.pending_action_id.unwrap(), true, true, 1);
    // Act: first slot has <3 seconds credit, second slot is independently due.
    let intents = runtime.tick(1_002, &player(), &targets, &[skill]);
    // Assert
    assert!(
        matches!(intents.as_slice(), [Intent::UseSkill { skill_id, .. }] if skill_id == "fire")
    );
    assert!(!runtime
        .slot_timers
        .ready(TimerIndex::for_slot(false, 0), 3_000));
    assert!(!runtime
        .slot_timers
        .ready(TimerIndex::for_slot(false, 1), 3_000));
}

#[test]
fn a_cooldown_rejected_attempt_consumes_the_slot_interval() {
    // Arrange
    let mut runtime = running(timed_config());
    let targets = [target("enemy", "强盗", TargetCapability::Enemy, 1_010)];
    let mut unavailable = skill("fire", 100);
    unavailable.ready = false;
    // Act: a due assistant slot must not bypass the real skill cooldown.
    let blocked = runtime.tick(1, &player(), &targets, &[unavailable]);
    // Assert
    assert!(!blocked.iter().any(|i| matches!(i, Intent::UseSkill { .. })));
    assert!(!runtime
        .slot_timers
        .ready(TimerIndex::for_slot(false, 0), 3_000));
    // Act / Assert: three admitted source callbacks, not elapsed wall seconds,
    // must pass before the same slot may issue another command.
    let early = runtime.tick(1_001, &player(), &targets, &[skill("fire", 100)]);
    assert!(!early.iter().any(|i| matches!(i, Intent::UseSkill { .. })));
    let middle = runtime.tick(2_000, &player(), &targets, &[skill("fire", 100)]);
    assert!(!middle.iter().any(|i| matches!(i, Intent::UseSkill { .. })));
    let due = runtime.tick(3_000, &player(), &targets, &[skill("fire", 100)]);
    assert!(matches!(
        due.as_slice(),
        [Intent::CancelNavigation { .. }, Intent::UseSkill { .. }]
    ));
}

#[test]
fn changing_interval_uses_current_slot_age_not_a_cached_skill_deadline() {
    // Arrange
    let mut runtime = running(timed_config());
    let targets = [target("enemy", "强盗", TargetCapability::Enemy, 1_010)];
    let skills = [skill("fire", 100)];
    runtime.tick(1, &player(), &targets, &skills);
    runtime.action_resolved(runtime.pending_action_id.unwrap(), true, true, 1);
    let mut configured = timed_config();
    configured.attack_skills[0].min_interval_ms = 1_000;
    runtime.update_config(configured).unwrap();
    // Act
    let intents = runtime.tick(1_000, &player(), &targets, &skills);
    // Assert
    assert!(matches!(intents.as_slice(), [Intent::UseSkill { .. }]));
}

#[test]
fn disabled_slot_keeps_counting_and_resumes_with_its_accumulated_credit() {
    // Arrange
    let mut runtime = running(timed_config());
    let targets = [target("enemy", "强盗", TargetCapability::Enemy, 1_010)];
    let skills = [skill("fire", 100)];
    runtime.tick(1, &player(), &targets, &skills);
    runtime.action_resolved(runtime.pending_action_id.unwrap(), true, true, 1);
    let mut disabled = timed_config();
    disabled.attack_skills[0].disabled = true;
    runtime.update_config(disabled).unwrap();
    runtime.tick(2_000, &player(), &targets, &skills);
    runtime.tick(3_000, &player(), &targets, &skills);
    runtime.update_config(timed_config()).unwrap();
    // Act: re-enabling preserves credit, but cannot grant a second decision.
    let early = runtime.tick(3_001, &player(), &targets, &skills);
    let intents = runtime.tick(4_000, &player(), &targets, &skills);
    // Assert
    assert!(early.is_empty());
    // Source keeps the in-flight pursuit when a slot is disabled. Re-enabling
    // the slot interrupts that route before casting, instead of having Apply
    // cancel it early.
    assert!(
        matches!(
            intents.as_slice(),
            [Intent::CancelNavigation { .. }, Intent::UseSkill { .. }]
        ),
        "{intents:?}"
    );
}

#[test]
fn stopping_does_not_reset_or_advance_slot_credit() {
    // Arrange
    let mut runtime = running(timed_config());
    let targets = [target("enemy", "强盗", TargetCapability::Enemy, 1_010)];
    let skills = [skill("fire", 100)];
    runtime.tick(1, &player(), &targets, &skills);
    runtime.stop(StopReason::UserRequested);
    runtime
        .start_at(8, runtime.revision, timed_config(), 100_000)
        .unwrap();
    // Act
    let intents = runtime.tick(100_001, &player(), &targets, &skills);
    // Assert
    assert!(!intents.iter().any(|i| matches!(i, Intent::UseSkill { .. })));
    assert!(!runtime
        .slot_timers
        .ready(TimerIndex::for_slot(false, 0), 3_000));
}
