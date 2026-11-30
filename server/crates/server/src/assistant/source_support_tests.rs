use super::*;

fn support_config() -> Config {
    let mut value = config(vec![activity(ActivityKind::Combat)]);
    let mut slot = value.attack_skills[0].clone();
    slot.quick_slot = Some(6);
    slot.min_interval_ms = 3_000;
    value.support_skills.push(slot);
    value
}

fn shield() -> SkillObservation {
    let mut value = skill("shield", 100);
    value.offensive = false;
    value
}

#[test]
fn auxiliary_cast_does_not_require_a_monster_or_create_a_fake_target_lease() {
    // Arrange
    let mut runtime = running(support_config());
    // Act
    let intents = runtime.tick(1, &player(), &[], &[shield()]);
    // Assert
    assert!(matches!(intents.as_slice(), [Intent::UseSkill {
        target_entity_id, skill_id, ..
    }] if target_entity_id == "player" && skill_id == "shield"));
    assert!(runtime.target.is_none());
    assert_eq!(runtime.phase, Phase::AwaitingAction);
}

#[test]
fn auxiliary_cast_does_not_require_auto_attack_enabled() {
    // Arrange
    let mut configured = support_config();
    configured.activities = vec![activity(ActivityKind::Gather)];
    let mut runtime = running(configured);
    let enemy = target("enemy", "强盗", TargetCapability::Enemy, 1_010);
    // Act
    let intents = runtime.tick(1, &player(), &[enemy], &[shield()]);
    // Assert
    assert!(
        matches!(intents.as_slice(), [Intent::UseSkill { target_entity_id, .. }]
        if target_entity_id == "player")
    );
}

#[test]
fn support_only_configuration_can_start_without_world_activities() {
    // Arrange
    let mut configured = support_config();
    configured.activities.clear();
    let mut runtime = Runtime::default();
    // Act
    let result = runtime.start(7, 0, configured);
    // Assert
    assert!(result.is_ok(), "{result:?}");
}

#[test]
fn disabled_auxiliary_slots_remain_valid_in_a_roaming_only_configuration() {
    // Arrange
    let mut configured = support_config();
    configured.activities.clear();
    configured.support_skills[0].disabled = true;
    // Act
    let result = configured.validate();
    // Assert
    assert_eq!(result, Ok(()));
}

#[test]
fn source_pickup_skin_gather_and_mine_take_priority_over_auxiliary_casts() {
    for (kind, capability) in [
        (ActivityKind::Pickup, TargetCapability::PickupItem),
        (ActivityKind::Skin, TargetCapability::SkinnableCorpse),
        (ActivityKind::Gather, TargetCapability::GatherNode),
        (ActivityKind::Mine, TargetCapability::MineNode),
    ] {
        // Arrange
        let mut configured = support_config();
        configured.activities.push(activity(kind));
        let mut runtime = running(configured);
        let resource = target("resource", "资源", capability, 1_005);
        // Act
        let intents = runtime.tick(1, &player(), &[resource], &[shield()]);
        // Assert
        assert!(
            matches!(
                intents.as_slice(),
                [Intent::PickupItem { .. }] | [Intent::ResourceAction { .. }]
            ),
            "{kind:?}: {intents:?}"
        );
        assert!(runtime
            .slot_timers
            .ready(TimerIndex::for_slot(true, 0), 3_000));
    }
}

#[test]
fn auxiliary_cast_cancels_roaming_before_issuing_the_self_cast() {
    // Arrange: first attempt consumes its interval while real cooldown rejects it.
    let mut runtime = running(support_config());
    let mut unavailable = shield();
    unavailable.ready = false;
    runtime.tick(1, &player(), &[], &[unavailable]);
    let navigation = runtime.pending_navigation_id.unwrap();
    // The source credits only actual MainLoop callbacks, not the two elapsed
    // seconds skipped by a jump straight to 3,000ms.
    runtime.tick(1_000, &player(), &[], &[shield()]);
    runtime.tick(2_000, &player(), &[], &[shield()]);
    // Act
    let intents = runtime.tick(3_000, &player(), &[], &[shield()]);
    // Assert
    assert!(
        matches!(intents.as_slice(), [Intent::CancelNavigation { navigation_id, .. },
        Intent::UseSkill { target_entity_id, .. }]
        if *navigation_id == navigation && target_entity_id == "player")
    );
    assert!(runtime.pending_navigation_id.is_none());
}

#[test]
fn pending_auxiliary_cast_cannot_be_overwritten_by_new_navigation_or_another_cast() {
    // Arrange
    let mut runtime = running(support_config());
    runtime.tick(1, &player(), &[], &[shield()]);
    let pending = runtime.pending_action_id;
    assert!(pending.is_some());
    // Act
    let intents = runtime.tick(3_000, &player(), &[], &[shield()]);
    // Assert
    assert!(intents.is_empty(), "{intents:?}");
    assert_eq!(runtime.pending_action_id, pending);
    assert_eq!(runtime.phase, Phase::AwaitingAction);
}

#[test]
fn completed_auxiliary_cast_releases_its_action_and_allows_normal_roaming() {
    // Arrange
    let mut runtime = running(support_config());
    runtime.tick(1, &player(), &[], &[shield()]);
    let action = runtime.pending_action_id.expect("self cast");
    runtime.action_resolved(action, true, true, 1);
    // Act
    let intents = runtime.tick(1_000, &player(), &[], &[shield()]);
    // Assert
    assert!(matches!(
        intents.as_slice(),
        [Intent::NavigateToRoam { .. }]
    ));
    assert!(runtime.pending_action_id.is_none());
    assert!(runtime.current_skill_id.is_empty());
}

#[test]
fn rejected_auxiliary_cast_respects_the_consumed_interval_without_sticking() {
    // Arrange
    let mut runtime = running(support_config());
    runtime.tick(1, &player(), &[], &[shield()]);
    runtime.action_resolved(
        runtime.pending_action_id.expect("self cast"),
        false,
        false,
        1,
    );
    // Act
    let intents = runtime.tick(1_000, &player(), &[], &[shield()]);
    // Assert
    assert!(matches!(
        intents.as_slice(),
        [Intent::NavigateToRoam { .. }]
    ));
    assert_eq!(runtime.statistics.failures.get("action-rejected"), Some(&1));
}

#[test]
fn active_buff_suppresses_targetless_auxiliary_cast_without_spending_its_timer() {
    // Arrange
    let mut configured = support_config();
    configured.support_skills[0].require_buff_absent = "火盾".into();
    let mut runtime = running(configured);
    let mut actor = player();
    actor.active_buffs.push("火盾".into());
    // Act
    let intents = runtime.tick(1, &actor, &[], &[shield()]);
    // Assert
    assert!(!intents.iter().any(|i| matches!(i, Intent::UseSkill { .. })));
    assert!(runtime
        .slot_timers
        .ready(TimerIndex::for_slot(true, 0), 3_000));
}

#[test]
fn explicit_enemy_conditions_cannot_be_satisfied_by_a_fabricated_self_target() {
    for boss_only in [false, true] {
        // Arrange
        let mut configured = support_config();
        configured.support_skills[0].boss_only = boss_only;
        configured.support_skills[0].target_life_below_percent = 50;
        let mut runtime = running(configured);
        let mut actor = player();
        actor.life = 1;
        // Act
        let intents = runtime.tick(1, &actor, &[], &[shield()]);
        // Assert
        assert!(!intents.iter().any(|i| matches!(i, Intent::UseSkill { .. })));
        assert!(runtime
            .slot_timers
            .ready(TimerIndex::for_slot(true, 0), 3_000));
    }
}

#[test]
fn exclusive_resource_action_is_not_interrupted_by_an_auxiliary_cast() {
    // Arrange
    let mut runtime = running(support_config());
    let mut actor = player();
    actor.exclusive_activity = true;
    // Act
    let intents = runtime.tick(1, &actor, &[], &[shield()]);
    // Assert
    assert!(matches!(
        intents.as_slice(),
        [Intent::StateChanged {
            reason: Some(StopReason::ExclusiveActivity),
            ..
        }]
    ));
    assert!(runtime
        .slot_timers
        .ready(TimerIndex::for_slot(true, 0), 3_000));
}

#[test]
fn auxiliary_cast_interrupts_enemy_pursuit_without_losing_the_enemy_lease() {
    // Arrange
    let mut runtime = running(support_config());
    let enemy = target("enemy", "强盗", TargetCapability::Enemy, 1_500);
    let mut unavailable = shield();
    unavailable.ready = false;
    runtime.tick(
        1,
        &player(),
        &[enemy.clone()],
        &[unavailable, skill("fire", 100)],
    );
    let navigation = runtime.pending_navigation_id.expect("pursuit");
    runtime.tick(
        1_000,
        &player(),
        &[enemy.clone()],
        &[shield(), skill("fire", 100)],
    );
    runtime.tick(
        2_000,
        &player(),
        &[enemy.clone()],
        &[shield(), skill("fire", 100)],
    );
    // Act
    let intents = runtime.tick(3_000, &player(), &[enemy], &[shield(), skill("fire", 100)]);
    // Assert
    assert!(
        matches!(intents.as_slice(), [Intent::CancelNavigation { navigation_id, .. },
        Intent::UseSkill { target_entity_id, .. }]
        if *navigation_id == navigation && target_entity_id == "player")
    );
    assert_eq!(runtime.target.as_ref().unwrap().entity_id, "enemy");
}

#[test]
fn newly_available_resource_preempts_enemy_pursuit_before_auxiliary_cast() {
    // Arrange
    let mut configured = support_config();
    configured.activities.push(activity(ActivityKind::Gather));
    let mut runtime = running(configured);
    let enemy = target("enemy", "强盗", TargetCapability::Enemy, 1_500);
    let mut unavailable = shield();
    unavailable.ready = false;
    runtime.tick(
        1,
        &player(),
        &[enemy.clone()],
        &[unavailable, skill("fire", 100)],
    );
    let navigation = runtime.pending_navigation_id.expect("pursuit");
    let herb = target("herb", "药草", TargetCapability::GatherNode, 1_005);
    runtime.tick(
        1_000,
        &player(),
        &[enemy.clone()],
        &[shield(), skill("fire", 100)],
    );
    runtime.tick(
        2_000,
        &player(),
        &[enemy.clone()],
        &[shield(), skill("fire", 100)],
    );
    // Act
    let intents = runtime.tick(
        3_000,
        &player(),
        &[enemy, herb],
        &[shield(), skill("fire", 100)],
    );
    // Assert
    assert!(
        matches!(intents.as_slice(), [Intent::CancelNavigation { navigation_id, .. },
        Intent::ResourceAction { activity: ActivityKind::Gather, target_entity_id, .. }]
        if *navigation_id == navigation && target_entity_id == "herb")
    );
    assert!(runtime
        .slot_timers
        .ready(TimerIndex::for_slot(true, 0), 3_000));
}

#[test]
fn self_cast_area_condition_counts_enemies_around_actor_not_distant_combat_target() {
    // Arrange
    let mut configured = support_config();
    configured.activities[0].filter.include_exact_names = vec!["远怪".into()];
    configured.support_skills[0].min_nearby_targets = 2;
    let mut runtime = running(configured);
    let targets = [
        target("far", "远怪", TargetCapability::Enemy, 2_000),
        target("near1", "近怪", TargetCapability::Enemy, 1_010),
        target("near2", "近怪", TargetCapability::Enemy, 1_020),
    ];
    // Act
    let intents = runtime.tick(1, &player(), &targets, &[shield(), skill("fire", 100)]);
    // Assert
    assert!(
        matches!(intents.as_slice(), [Intent::UseSkill { skill_id, target_entity_id, .. }]
        if skill_id == "shield" && target_entity_id == "player")
    );
}

#[test]
fn rejected_self_cast_clears_cast_status_without_inventing_a_pursuit() {
    // Arrange
    let mut runtime = running(support_config());
    runtime.tick(1, &player(), &[], &[shield()]);
    let action = runtime.pending_action_id.expect("self cast");
    // Act
    runtime.action_resolved(action, false, false, 1);
    // Assert
    assert!(runtime.pending_action_id.is_none());
    assert!(runtime.current_skill_id.is_empty());
    assert!(runtime.target.is_none());
    assert_eq!(runtime.phase, Phase::Searching);
}
