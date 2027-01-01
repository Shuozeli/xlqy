use super::*;

#[test]
fn unavailable_attack_pursues_or_swings_at_the_same_enemy_instead_of_suspending() {
    for reason in [
        "empty",
        "unlearned",
        "cooldown",
        "resources",
        "passive",
        "disabled",
        "interval",
    ] {
        // Arrange: source AutoAttack calls DoRun(Npc->m_X, Npc->m_Y)
        // whenever AutoUseSkill did not queue a command (Assistant.cpp:588).
        // Departure (owner, 2026-12-17): beside the enemy, a hero who cannot
        // cast any skill attacks without one. Waiting for a cooldown or an
        // interval, or every row switched off, still only pursues.
        let swings = matches!(reason, "empty" | "unlearned" | "resources" | "passive");
        let mut configured = config(vec![activity(ActivityKind::Combat)]);
        configured.attack_skills[0].min_interval_ms = 3_000;
        configured.attack_skills[0].disabled = reason == "disabled";
        let mut runtime = running(configured);
        let mut actor = player();
        let mut bound = skill("fire", 100);
        match reason {
            "empty" => actor.quick_skill_ids[0].clear(),
            "unlearned" => actor.quick_skill_ids[0] = "not-learned".into(),
            "cooldown" => bound.ready = false,
            "resources" => bound.shortage = Some(crate::skills::CastShortage::Thew),
            "passive" => bound.active_castable = false,
            "interval" => runtime.slot_timers.consume(TimerIndex::for_slot(false, 0)),
            _ => {}
        }
        let targets = [target("enemy", "强盗", TargetCapability::Enemy, 1_010)];
        // Act
        let intents = runtime.tick(1, &actor, &targets, &[bound]);
        // Assert
        if swings {
            assert!(
                matches!(intents.as_slice(), [Intent::BasicAttack { target_entity_id, .. }]
                    if target_entity_id == "enemy"),
                "{reason}: {intents:?}"
            );
        } else {
            assert!(
                matches!(intents.as_slice(), [Intent::NavigateToEntity {
                target_entity_id, desired_range_x: 0, desired_range_y: 0,
                desired_distance: None, activity: ActivityKind::Combat, ..
            }] if target_entity_id == "enemy"),
                "{reason}: {intents:?}"
            );
            assert_eq!(runtime.phase, Phase::Pursuing, "{reason}");
        }
        assert_eq!(runtime.target.as_ref().unwrap().entity_id, "enemy");
        assert!(runtime.pending_action_id.is_none());
    }
}

#[test]
fn a_swing_in_progress_is_left_alone_until_a_skill_can_be_paid_for() {
    // Arrange: the ordinary attack repeats by itself and makes the actor
    // "not prepared" for a cast.
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let mut actor = player();
    let mut bound = skill("fire", 100);
    bound.shortage = Some(crate::skills::CastShortage::Thew);
    let targets = [target("enemy", "强盗", TargetCapability::Enemy, 1_010)];
    runtime.tick(1, &actor, &targets, std::slice::from_ref(&bound));
    actor.basic_attack_target = "enemy".into();
    actor.cast_prepared = false;

    // Act
    let swinging = runtime.tick(1_001, &actor, &targets, std::slice::from_ref(&bound));
    let attempts = runtime.source_attempt_count;
    bound.shortage = None;
    let paid = runtime.tick(2_001, &actor, &targets, &[bound]);

    // Assert: each callback of the fight counts towards giving up.
    assert_eq!(swinging, []);
    assert_eq!(attempts, 2);
    assert!(
        matches!(paid.as_slice(), [Intent::PrepareCombat { .. }]),
        "{paid:?}"
    );
}

#[test]
fn a_hero_without_a_skill_walks_up_to_the_enemy_before_he_swings() {
    // Arrange
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let actor = player();
    let beyond = target("enemy", "强盗", TargetCapability::Enemy, 1_064);
    let beside = target("enemy", "强盗", TargetCapability::Enemy, 1_063);

    // Act
    let walking = runtime.tick(1, &actor, &[beyond], &[]);
    let swinging = runtime.tick(1_001, &actor, &[beside], &[]);

    // Assert
    assert!(matches!(
        walking.as_slice(),
        [Intent::NavigateToEntity { .. }]
    ));
    assert!(matches!(
        swinging.as_slice(),
        [Intent::CancelNavigation { .. }, Intent::BasicAttack { .. }]
    ));
}

#[test]
fn a_hero_who_can_get_no_nearer_swings_from_where_he_stands() {
    // Arrange: the nearest free cell is exactly 64 wide of the enemy.
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let actor = player();
    let enemy = target("enemy", "强盗", TargetCapability::Enemy, 1_064);
    runtime.tick(1, &actor, std::slice::from_ref(&enemy), &[]);
    let navigation_id = runtime.pending_navigation_id.unwrap();
    runtime.stuck_beside(
        navigation_id,
        "enemy",
        (actor.x, actor.y),
        (enemy.x, enemy.y),
    );
    runtime.navigation_rejected(navigation_id);

    // Act
    let swinging = runtime.tick(1_001, &actor, &[enemy], &[]);

    // Assert
    assert!(
        matches!(swinging.as_slice(), [Intent::BasicAttack { .. }]),
        "{swinging:?}"
    );
}

#[test]
fn running_dorun_retargets_the_same_navigation_when_the_enemy_moves() {
    // Arrange: an empty attack key makes source AutoUseSkill fail, so each
    // admitted Assistant.cpp callback calls DoRun for the leased enemy. The
    // second call happens while KmNpc is already in NPC_RUN.
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let mut actor = player();
    actor.quick_skill_ids[0].clear();
    let first_target = target("enemy", "强盗", TargetCapability::Enemy, 1_500);
    let first = runtime.tick(1, &actor, &[first_target], &[]);
    let navigation_id = match first.as_slice() {
        [Intent::NavigateToEntity { navigation_id, .. }] => *navigation_id,
        other => panic!("initial DoRun: {other:?}"),
    };
    let moved_target = target("enemy", "强盗", TargetCapability::Enemy, 1_700);

    // Act: the next source MainLoop observes the same enemy at a new point.
    let retarget = runtime.tick(1_001, &actor, &[moved_target], &[]);

    // Assert: DoRun while Run only replaces m_Dest. It does not cancel the
    // route or allocate a fresh navigation identity before OnRun reaches the
    // next waypoint and performs FindPath.
    assert!(
        matches!(
            retarget.as_slice(),
            [Intent::NavigateToEntity {
                navigation_id: repeated,
                target_entity_id,
                ..
            }] if *repeated == navigation_id && target_entity_id == "enemy"
        ),
        "{retarget:?}"
    );
    assert_eq!(runtime.pending_navigation_id, Some(navigation_id));
}

#[test]
fn rebinding_an_empty_key_during_pursuit_casts_when_its_original_timer_is_ready() {
    // Arrange: the failed empty-key attempt must consume its slot credit.
    let mut configured = config(vec![activity(ActivityKind::Combat)]);
    configured.attack_skills[0].min_interval_ms = 3_000;
    let mut runtime = running(configured.clone());
    let mut actor = player();
    actor.quick_skill_ids[0].clear();
    let targets = [target("enemy", "强盗", TargetCapability::Enemy, 1_070)];
    let skills = [skill("ice", 100)];
    let initial = runtime.tick(1, &actor, &targets, &skills);
    assert!(matches!(
        initial.as_slice(),
        [Intent::NavigateToEntity { .. }]
    ));
    let run_id = runtime.run_id;
    let revision = runtime.revision;
    // Act / Assert: rebinding does not refill the consumed original timer.
    actor.quick_skill_ids[0] = "ice".into();
    let waiting = runtime.tick(1_001, &actor, &targets, &skills);
    assert!(matches!(
        waiting.as_slice(),
        [Intent::NavigateToEntity { navigation_id: repeated, .. }]
            if *repeated == runtime.pending_navigation_id.unwrap()
    ));
    assert_eq!(runtime.phase, Phase::Pursuing);
    // The skipped second would not have credited the source slot. Admit its
    // second callback before the due third callback below.
    let middle = runtime.tick(2_001, &actor, &targets, &skills);
    assert!(matches!(
        middle.as_slice(),
        [Intent::NavigateToEntity { .. }]
    ));
    // Act / Assert: at the original three-callback interval, cast new binding.
    let ready = runtime.tick(3_001, &actor, &targets, &skills);
    assert!(
        matches!(ready.as_slice(), [Intent::CancelNavigation { .. }, Intent::UseSkill {
        skill_id, target_entity_id, ..
    }] if skill_id == "ice" && target_entity_id == "enemy")
    );
    assert_eq!((runtime.run_id, runtime.revision), (run_id, revision));
    assert_eq!(runtime.config.as_ref(), Some(&configured));
}

#[test]
fn fifty_issued_attacks_drop_only_the_exhausted_enemy() {
    // Arrange: source AutoAttack increments m_AttackCount whenever a skill is
    // issued, then deletes only that client's cached NPC on the next callback.
    // The remake departs from the source for a monster that loses life
    // (`combat_progress_tests.rs`); this one never does, so the limit holds.
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let actor = player();
    let targets = [
        target("stubborn", "打不死的强盗", TargetCapability::Enemy, 1_010),
        target("next", "山贼", TargetCapability::Enemy, 1_020),
    ];
    let skills = [skill("fire", 100)];
    for attempt in 0..50_u64 {
        let now_ms = 1 + attempt * 1_000;
        let intents = runtime.tick(now_ms, &actor, &targets, &skills);
        assert!(matches!(
            intents.as_slice(),
            [Intent::UseSkill {
                target_entity_id,
                action_id: _,
                ..
            }] if target_entity_id == "stubborn"
        ));
        let action_id = runtime.pending_action_id.expect("issued attack");
        runtime.action_resolved(action_id, true, true, now_ms);
    }

    // Act: the 51st source callback observes the exhausted lease.
    let exhausted = runtime.tick(50_001, &actor, &targets, &skills);
    let next = runtime.tick(51_001, &actor, &targets, &skills);

    // Assert: the authoritative monster still exists for other players, while
    // this assistant skips it and can acquire the next eligible enemy.
    assert!(matches!(
        exhausted.as_slice(),
        [Intent::ReleaseCompanions { token }] if token.target_entity_id == "stubborn"
    ));
    assert!(matches!(
        next.as_slice(),
        [Intent::UseSkill {
            target_entity_id,
            ..
        }] if target_entity_id == "next"
    ));
    assert_eq!(runtime.target.as_ref().unwrap().entity_id, "next");
}

fn exhausted_enemy_fixture() -> (Runtime, PlayerObservation, TargetObservation) {
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let actor = player();
    let enemy = target("stubborn", "打不死的强盗", TargetCapability::Enemy, 1_500);
    let first = runtime.tick(1, &actor, &[enemy.clone()], &[]);
    assert!(matches!(
        first.as_slice(),
        [Intent::NavigateToEntity { target_entity_id, .. }] if target_entity_id == "stubborn"
    ));
    runtime.source_attempt_count = 50;
    let exhausted = runtime.tick(1_001, &actor, &[enemy.clone()], &[]);
    assert!(matches!(
        exhausted.as_slice(),
        [Intent::ReleaseCompanions { token }] if token.target_entity_id == "stubborn"
    ));
    (runtime, actor, enemy)
}

#[test]
fn exhausted_enemy_stays_suppressed_while_continuously_visible() {
    // Arrange: the source client's Npc->Delete removed this name locally,
    // even though the authoritative NPC still appears in Web observations.
    let (mut runtime, actor, enemy) = exhausted_enemy_fixture();

    // Act
    let intents = runtime.tick(2_001, &actor, &[enemy], &[]);

    // Assert
    assert!(matches!(intents.as_slice(), [Intent::NavigateToRoam { .. }]));
    assert!(runtime.target.is_none());
    assert!(runtime.ignored_combat_targets.contains("stubborn"));
    assert_eq!(runtime.source_attempt_count, 50);
}

#[test]
fn exhausted_enemy_is_selectable_after_absence_and_same_id_reintroduction() {
    // Arrange: the source first misses its locally deleted name, then a
    // later MapNpc reintroduces that same opaque name after a visibility gap.
    let (mut runtime, actor, enemy) = exhausted_enemy_fixture();
    runtime.tick(2_001, &actor, &[], &[]);

    // Act
    let intents = runtime.tick(3_001, &actor, &[enemy], &[]);

    // Assert: acquiring a fresh name resets the shared m_AttackCount.
    assert!(intents.iter().any(|intent| matches!(
        intent,
        Intent::NavigateToEntity { target_entity_id, .. } if target_entity_id == "stubborn"
    )), "{intents:?}");
    assert_eq!(runtime.target.as_ref().unwrap().entity_id, "stubborn");
    assert_eq!(runtime.source_attempt_count, 0);
    assert!(!runtime.ignored_combat_targets.contains("stubborn"));
}

#[test]
fn blocked_combat_routes_retain_the_lease_until_the_source_limit() {
    // Arrange: a failed DoRun increments m_AttackCount in the source but keeps
    // m_AttNpc, so a blocked enemy cannot be reacquired forever with count 0.
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let actor = player();
    let targets = [target(
        "unreachable",
        "悬崖上的强盗",
        TargetCapability::Enemy,
        1_500,
    )];

    // Act: model 50 independently rejected source movement attempts.
    for attempt in 0..50_u64 {
        let intents = runtime.tick(1 + attempt * 1_000, &actor, &targets, &[]);
        let navigation_id = match intents.as_slice() {
            [Intent::NavigateToEntity { navigation_id, .. }] => *navigation_id,
            other => panic!("attempt {attempt}: {other:?}"),
        };
        runtime.navigation_rejected(navigation_id);
        assert_eq!(
            runtime
                .target
                .as_ref()
                .map(|lease| lease.entity_id.as_str()),
            Some("unreachable"),
            "attempt {attempt}"
        );
    }
    let exhausted = runtime.tick(50_001, &actor, &targets, &[]);

    // Assert: exhaustion is local to this assistant and does not manufacture
    // a global monster death or immediately start another blocked route.
    assert!(matches!(
        exhausted.as_slice(),
        [Intent::ReleaseCompanions { token }] if token.target_entity_id == "unreachable"
    ));
    assert!(runtime.target.is_none());
    let fallback = runtime.tick(51_001, &actor, &targets, &[]);
    assert!(matches!(
        fallback.as_slice(),
        [Intent::NavigateToRoam { .. }]
    ));
}
