use super::*;

#[test]
fn companions_receive_target_before_distance_preparation_or_empty_key_fallback() {
    for mode in ["distant", "mounted", "empty-key", "ready"] {
        // Arrange: Assistant.cpp assigns Pet and Summon before all three checks.
        let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
        let mut actor = player();
        actor.has_living_companions = true;
        let mut enemy = target("enemy", "强盗", TargetCapability::Enemy, 1_010);
        match mode {
            "distant" => enemy.x = 1_500,
            "mounted" => {
                actor.mounted = true;
                actor.cast_prepared = false;
            }
            "empty-key" => actor.quick_skill_ids[0].clear(),
            _ => {}
        }
        // Act
        let intents = runtime.tick(1_000, &actor, &[enemy], &[skill("fire", 100)]);
        // Assert
        let [Intent::CoordinateCompanions { token }, next] = intents.as_slice() else {
            panic!("{mode}: {intents:?}");
        };
        assert_eq!(token.target_entity_id, "enemy");
        assert_eq!(token.map_id, actor.map_id);
        assert!(runtime.accepts_companion_target(token));
        match mode {
            "distant" => assert!(matches!(
                next,
                Intent::NavigateToEntity {
                    desired_distance: Some(400),
                    ..
                }
            )),
            "mounted" => assert!(matches!(next, Intent::PrepareCombat { .. })),
            "empty-key" => assert!(matches!(
                next,
                Intent::NavigateToEntity {
                    desired_range_x: 0,
                    ..
                }
            )),
            _ => assert!(matches!(next, Intent::UseSkill { .. })),
        }
    }
}

#[test]
fn noncombat_and_busy_states_do_not_assign_companion_targets() {
    for mode in ["absent", "dead", "casting", "exclusive", "resource"] {
        // Arrange
        let mut runtime = running(config(vec![
            activity(ActivityKind::Gather),
            activity(ActivityKind::Combat),
        ]));
        let mut actor = player();
        actor.has_living_companions = mode != "absent";
        actor.dead = mode == "dead";
        actor.casting_or_gathering = mode == "casting";
        actor.exclusive_activity = mode == "exclusive";
        let mut targets = vec![target("enemy", "强盗", TargetCapability::Enemy, 1_010)];
        if mode == "resource" {
            // AutoGet only keeps priority when the enemy is not nearer.
            targets.push(target("herb", "药草", TargetCapability::GatherNode, 1_005));
        }
        // Act
        let intents = runtime.tick(1_000, &actor, &targets, &[skill("fire", 100)]);
        // Assert
        assert!(
            !intents
                .iter()
                .any(|i| matches!(i, Intent::CoordinateCompanions { .. })),
            "{mode}: {intents:?}"
        );
    }
}

#[test]
fn exhausted_enemy_revokes_pet_and_summon_target_after_source_assignment() {
    // Arrange: source AutoAttack assigns both owned targets before checking
    // m_AttackCount, then clears both when the count has reached 50.
    // The monster never loses life, so no progress restarts the count.
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let mut actor = player();
    actor.has_living_companions = true;
    let targets = [target(
        "stubborn",
        "打不死的强盗",
        TargetCapability::Enemy,
        1_010,
    )];
    let skills = [skill("fire", 100)];
    for attempt in 0..50_u64 {
        let now_ms = 1 + attempt * 1_000;
        let intents = runtime.tick(now_ms, &actor, &targets, &skills);
        assert!(matches!(
            intents.as_slice(),
            [Intent::CoordinateCompanions { .. }, Intent::UseSkill { .. }]
        ));
        let action_id = runtime.pending_action_id.expect("issued attack");
        runtime.action_resolved(action_id, true, true, now_ms);
    }

    // Act
    let intents = runtime.tick(50_001, &actor, &targets, &skills);

    // Assert: preserve the original assign-then-clear ordering and accept only
    // the correlated release after this runtime suppressed that exact target.
    let [Intent::CoordinateCompanions { token: assigned }, Intent::ReleaseCompanions { token }] =
        intents.as_slice()
    else {
        panic!("{intents:?}");
    };
    assert_eq!(assigned.target_entity_id, token.target_entity_id);
    assert!(!runtime.accepts_companion_target(assigned));
    assert!(runtime.accepts_companion_release(token));
    assert!(runtime.target.is_none());
}

#[test]
fn exhausted_enemy_requests_companion_release_without_a_living_companion_observation() {
    // Arrange: a dead pet or summon can retain its last owned target even
    // though observe_world correctly reports no living companions. The source
    // clears both object pointers unconditionally at m_AttackCount 50.
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let actor = player();
    assert!(!actor.has_living_companions);
    let targets = [target(
        "stubborn",
        "打不死的强盗",
        TargetCapability::Enemy,
        1_010,
    )];
    let skills = [skill("fire", 100)];
    for attempt in 0..50_u64 {
        let now_ms = 1 + attempt * 1_000;
        let intents = runtime.tick(now_ms, &actor, &targets, &skills);
        assert!(matches!(intents.as_slice(), [Intent::UseSkill { .. }]));
        let action_id = runtime.pending_action_id.expect("issued attack");
        runtime.action_resolved(action_id, true, true, now_ms);
    }

    // Act
    let intents = runtime.tick(50_001, &actor, &targets, &skills);

    // Assert
    let [Intent::ReleaseCompanions { token }] = intents.as_slice() else {
        panic!("source must clear a dead companion's retained target: {intents:?}");
    };
    assert_eq!(token.target_entity_id, "stubborn");
    assert!(runtime.accepts_companion_release(token));
}
