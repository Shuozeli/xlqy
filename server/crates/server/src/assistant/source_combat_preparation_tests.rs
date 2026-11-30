use super::*;

fn setup() -> (
    Runtime,
    PlayerObservation,
    Vec<TargetObservation>,
    Vec<SkillObservation>,
) {
    let mut configured = config(vec![activity(ActivityKind::Combat)]);
    configured.attack_skills[0].min_interval_ms = 60_000;
    let mut actor = player();
    actor.mounted = true;
    actor.cast_prepared = false;
    (
        running(configured),
        actor,
        vec![target("enemy", "强盗", TargetCapability::Enemy, 1_010)],
        vec![skill("fire", 100)],
    )
}

fn request(
    runtime: &mut Runtime,
    actor: &PlayerObservation,
    targets: &[TargetObservation],
    skills: &[SkillObservation],
) -> CombatPreparation {
    let intents = runtime.tick(1_000, actor, targets, skills);
    match intents.as_slice() {
        [Intent::PrepareCombat { token }] => token.clone(),
        _ => panic!("expected preparation before skill selection, got {intents:?}"),
    }
}

fn attack_credit(runtime: &Runtime) -> bool {
    runtime
        .slot_timers
        .ready(TimerIndex::for_slot(false, 0), 60_000)
}

#[test]
fn mounted_attack_requests_preparation_without_selecting_or_consuming_a_slot() {
    // Arrange
    let (mut runtime, actor, targets, _) = setup();
    // Act: even a missing skill must not be evaluated before dismounting.
    let token = request(&mut runtime, &actor, &targets, &[]);
    // Assert
    assert!(runtime.accepts_combat_preparation(&token));
    assert!(attack_credit(&runtime));
    assert!(runtime.pending_action_id.is_none());
    assert!(runtime.current_skill_id.is_empty());
}

#[test]
fn unmounted_but_nonstanding_actor_also_prepares_before_spending_attack_credit() {
    // Arrange
    let (mut runtime, mut actor, targets, skills) = setup();
    actor.mounted = false;
    // Act
    request(&mut runtime, &actor, &targets, &skills);
    // Assert
    assert!(attack_credit(&runtime));
}

#[test]
fn distant_enemy_is_pursued_while_mounted_without_considering_skill_availability() {
    // Arrange
    let (mut runtime, actor, mut targets, _) = setup();
    targets[0].x = 1_500;
    // Act
    let intents = runtime.tick(1_000, &actor, &targets, &[]);
    // Assert
    assert!(matches!(
        intents.as_slice(),
        [Intent::NavigateToEntity {
            activity: ActivityKind::Combat,
            desired_distance: Some(400),
            ..
        }]
    ));
    assert!(attack_credit(&runtime));
    assert!(runtime.pending_preparation.is_none());
}

#[test]
fn rejected_dismount_preserves_credit_and_retries_preparation_on_next_decision() {
    // Arrange
    let (mut runtime, actor, targets, skills) = setup();
    let token = request(&mut runtime, &actor, &targets, &skills);
    // Act
    let rejected = runtime.combat_prepared(&token, false, &actor, &targets, &skills);
    // Assert: source failed GetDownMount follows the target, without a cast.
    assert!(matches!(
        rejected.as_slice(),
        [Intent::NavigateToEntity {
            desired_range_x: 0,
            desired_range_y: 0,
            ..
        }]
    ));
    assert!(attack_credit(&runtime));
    assert!(runtime.pending_action_id.is_none());
    assert!(runtime.tick(1_100, &actor, &targets, &skills).is_empty());
    let next = runtime.tick(2_000, &actor, &targets, &skills);
    let new_token = match next.as_slice() {
        [Intent::CancelNavigation { .. }, Intent::PrepareCombat { token }] => token,
        _ => panic!("expected pursuit interruption and preparation retry: {next:?}"),
    };
    assert_ne!(new_token.preparation_id, token.preparation_id);
    assert!(attack_credit(&runtime));
}

#[test]
fn successful_preparation_can_cast_in_the_same_decision_and_consumes_only_then() {
    // Arrange
    let (mut runtime, mut actor, targets, skills) = setup();
    let token = request(&mut runtime, &actor, &targets, &skills);
    actor.mounted = false;
    actor.cast_prepared = true;
    // Act
    let followups = runtime.combat_prepared(&token, true, &actor, &targets, &skills);
    // Assert
    assert!(matches!(followups.as_slice(), [Intent::UseSkill {
        target_entity_id, skill_id, ..
    }] if target_entity_id == "enemy" && skill_id == "fire"));
    assert!(!attack_credit(&runtime));
    assert!(runtime.pending_preparation.is_none());
    assert!(runtime.pending_action_id.is_some());
    assert!(runtime
        .combat_prepared(&token, true, &actor, &targets, &skills)
        .is_empty());
}

#[test]
fn transport_success_does_not_override_actual_mount_or_stance() {
    for still_mounted in [true, false] {
        // Arrange
        let (mut runtime, mut actor, targets, skills) = setup();
        let token = request(&mut runtime, &actor, &targets, &skills);
        actor.mounted = still_mounted;
        actor.cast_prepared = still_mounted; // also reject contradictory input.
                                             // Act
        let followups = runtime.combat_prepared(&token, true, &actor, &targets, &skills);
        // Assert
        assert!(!followups
            .iter()
            .any(|intent| matches!(intent, Intent::UseSkill { .. })));
        assert!(attack_credit(&runtime));
    }
}

#[test]
fn wrong_preparation_identity_cannot_consume_or_clear_the_current_preparation() {
    for field in 0..5 {
        // Arrange
        let (mut runtime, mut actor, targets, skills) = setup();
        let token = request(&mut runtime, &actor, &targets, &skills);
        let mut wrong = token.clone();
        match field {
            0 => wrong.run_id += 1,
            1 => wrong.revision += 1,
            2 => wrong.preparation_id += 1,
            3 => wrong.map_id = "other-map".into(),
            _ => wrong.target_entity_id = "other-target".into(),
        }
        actor.mounted = false;
        actor.cast_prepared = true;
        // Act
        let intents = runtime.combat_prepared(&wrong, true, &actor, &targets, &skills);
        // Assert
        assert!(intents.is_empty());
        assert!(runtime.accepts_combat_preparation(&token));
        assert!(attack_credit(&runtime));
    }
}

#[test]
fn config_apply_preserves_pending_preparation_without_spending_credit() {
    // Arrange: source Button4Click saves settings while the dismount needed
    // for the already-selected attack is in progress.
    let (mut runtime, actor, targets, skills) = setup();
    let token = request(&mut runtime, &actor, &targets, &skills);
    let configured = runtime.config.clone().unwrap();

    // Act
    let intents = runtime.update_config(configured).unwrap();

    // Assert
    assert!(intents.is_empty());
    assert!(runtime.accepts_combat_preparation(&token));
    assert!(attack_credit(&runtime));
}

#[test]
fn restart_invalidates_pending_preparation_without_spending_credit() {
    // Arrange
    let (mut runtime, actor, targets, skills) = setup();
    let token = request(&mut runtime, &actor, &targets, &skills);
    let configured = runtime.config.clone().unwrap();
    runtime.stop(StopReason::UserRequested);
    runtime
        .start_at(8, runtime.revision, configured, 1_050)
        .unwrap();
    let next = runtime.tick(2_000, &actor, &targets, &skills);
    let [Intent::PrepareCombat { token: current }] = next.as_slice() else {
        panic!("new preparation expected: {next:?}")
    };

    // Act
    let stale = runtime.combat_prepared(&token, true, &actor, &targets, &skills);

    // Assert
    assert!(stale.is_empty());
    assert!(runtime.accepts_combat_preparation(current));
    assert!(attack_credit(&runtime));
}

#[test]
fn completion_revalidates_map_life_activity_and_target_before_skill_selection() {
    for change in 0..7 {
        // Arrange
        let (mut runtime, mut actor, mut targets, skills) = setup();
        let token = request(&mut runtime, &actor, &targets, &skills);
        actor.mounted = false;
        actor.cast_prepared = true;
        match change {
            0 => actor.map_id = "other-map".into(),
            1 => actor.dead = true,
            2 => actor.exclusive_activity = true,
            3 => actor.casting_or_gathering = true,
            4 => targets.clear(),
            5 => targets[0].life = 0,
            _ => targets[0].x = 1_500,
        }
        // Act
        let followups = runtime.combat_prepared(&token, true, &actor, &targets, &skills);
        // Assert
        assert!(!followups
            .iter()
            .any(|intent| matches!(intent, Intent::UseSkill { .. })));
        assert!(attack_credit(&runtime));
        assert!(runtime.pending_preparation.is_none());
    }
}

#[test]
fn source_distance_uses_floor_ellipse_instead_of_a_rectangle() {
    // Arrange: x/y offsets and expected GetDistance <= 400.
    let cases = [
        (400, 0, true),
        (401, 0, false),
        (0, 200, true),
        (0, 201, false),
        (400, 200, false),
        (400, 14, true),
        (400, 15, false),
    ];
    for (x, y, expected) in cases {
        // Act
        let actual = source_distance_in_range(0, 0, x, y, 400);
        // Assert
        assert_eq!(actual, expected, "offset ({x}, {y})");
    }
}

#[test]
fn already_casting_or_gathering_never_starts_attack_preparation() {
    // Arrange
    let (mut runtime, mut actor, targets, skills) = setup();
    actor.casting_or_gathering = true;
    // Act
    let intents = runtime.tick(1_000, &actor, &targets, &skills);
    // Assert
    assert!(intents.is_empty());
    assert!(attack_credit(&runtime));
    assert!(runtime.pending_preparation.is_none());
}

#[test]
fn auxiliary_slot_still_consumes_before_its_dismount_preparation() {
    // Arrange: source AutoSkill intentionally has the opposite ordering.
    let (mut runtime, actor, targets, _) = setup();
    let mut support = runtime.config.as_ref().unwrap().attack_skills[0].clone();
    support.quick_slot = Some(6);
    runtime
        .config
        .as_mut()
        .unwrap()
        .support_skills
        .push(support);
    let mut shield = skill("shield", 100);
    shield.offensive = false;
    // Act
    let intents = runtime.tick(1_000, &actor, &targets, &[shield]);
    // Assert
    assert!(
        matches!(intents.as_slice(), [Intent::UseSkill { target_entity_id, .. }]
        if target_entity_id == "player")
    );
    assert!(!runtime
        .slot_timers
        .ready(TimerIndex::for_slot(true, 0), 60_000));
    assert!(attack_credit(&runtime));
}
