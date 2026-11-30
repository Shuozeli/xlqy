use super::*;

fn resource_case(
    activity_kind: ActivityKind,
) -> (TargetCapability, &'static str, u8) {
    match activity_kind {
        ActivityKind::Gather => (TargetCapability::GatherNode, "莲花", 5),
        ActivityKind::Mine => (TargetCapability::MineNode, "铁矿", 6),
        ActivityKind::Skin => (TargetCapability::SkinnableCorpse, "兔子", 1),
        other => panic!("not a source resource activity: {other:?}"),
    }
}

fn exhausted_resource_fixture(
    activity_kind: ActivityKind,
) -> (Runtime, PlayerObservation, TargetObservation, u8) {
    let (capability, name, limit) = resource_case(activity_kind);
    let mut runtime = running(config(vec![activity(activity_kind)]));
    let actor = player();
    let resource = target("same-resource", name, capability, 1_500);
    let first = runtime.tick(1, &actor, &[resource.clone()], &[]);
    assert!(matches!(
        first.as_slice(),
        [Intent::NavigateToEntity { activity, .. }] if *activity == activity_kind
    ));
    runtime.source_attempt_count = limit;
    let exhausted = runtime.tick(1_001, &actor, &[resource.clone()], &[]);
    assert!(exhausted.is_empty(), "{activity_kind:?}: {exhausted:?}");
    assert!(runtime.target.is_none());
    (runtime, actor, resource, limit)
}

#[test]
fn exhausted_resources_stay_suppressed_while_continuously_visible() {
    for activity_kind in [ActivityKind::Gather, ActivityKind::Mine, ActivityKind::Skin] {
        // Arrange: all three source resource branches locally delete the
        // cached NPC at their respective attempt limits.
        let (mut runtime, actor, resource, limit) = exhausted_resource_fixture(activity_kind);

        // Act
        let intents = runtime.tick(2_001, &actor, &[resource], &[]);

        // Assert
        assert!(matches!(intents.as_slice(), [Intent::NavigateToRoam { .. }]));
        assert!(runtime.target.is_none());
        assert!(runtime.ignored_resource_targets.contains("same-resource"));
        assert_eq!(runtime.source_attempt_count, limit);
    }
}

#[test]
fn exhausted_resources_are_selectable_after_absence_and_same_id_reintroduction() {
    for activity_kind in [ActivityKind::Gather, ActivityKind::Mine, ActivityKind::Skin] {
        // Arrange: a later source callback observes that the locally deleted
        // name is absent before MapNpc reintroduces that same opaque name.
        let (mut runtime, actor, resource, _) = exhausted_resource_fixture(activity_kind);
        runtime.tick(2_001, &actor, &[], &[]);

        // Act
        let intents = runtime.tick(3_001, &actor, &[resource], &[]);

        // Assert: a fresh name acquisition resets the shared attempt count.
        assert!(intents.iter().any(|intent| matches!(
            intent,
            Intent::NavigateToEntity { activity, target_entity_id, .. }
                if *activity == activity_kind && target_entity_id == "same-resource"
        )), "{activity_kind:?}: {intents:?}");
        assert_eq!(runtime.target.as_ref().unwrap().entity_id, "same-resource");
        assert_eq!(runtime.source_attempt_count, 0);
        assert!(!runtime.ignored_resource_targets.contains("same-resource"));
    }
}

#[test]
fn rejected_resource_routes_keep_the_cached_target_until_the_source_limit() {
    for activity_kind in [
        ActivityKind::Gather,
        ActivityKind::Mine,
        ActivityKind::Skin,
    ] {
        // Arrange: Assistant.cpp keeps m_GetNpc/m_DigNpc/m_PeelNpc and
        // increments m_AttackCount when DoRun cannot enter NPC_RUN.
        let (capability, name, limit) = resource_case(activity_kind);
        let mut runtime = running(config(vec![activity(activity_kind)]));
        let actor = player();
        let targets = [target("blocked-resource", name, capability, 1_500)];

        // Act: reject the exact number of source movement attempts.
        for attempt in 0..limit {
            let intents = runtime.tick(1 + u64::from(attempt) * 1_000, &actor, &targets, &[]);
            let navigation_id = match intents.as_slice() {
                [Intent::NavigateToEntity {
                    navigation_id,
                    activity,
                    ..
                }] if *activity == activity_kind => *navigation_id,
                other => panic!("{activity_kind:?} attempt {attempt}: {other:?}"),
            };
            runtime.navigation_rejected(navigation_id);
            assert_eq!(
                runtime
                    .target
                    .as_ref()
                    .map(|lease| lease.entity_id.as_str()),
                Some("blocked-resource"),
                "{activity_kind:?} attempt {attempt}"
            );
        }
        let exhausted = runtime.tick(1 + u64::from(limit) * 1_000, &actor, &targets, &[]);

        // Assert: the target is ignored only for this Assistant run; the
        // shared world target remains available to other players.
        assert!(exhausted.is_empty(), "{activity_kind:?}: {exhausted:?}");
        assert!(runtime.target.is_none(), "{activity_kind:?}");
        assert!(matches!(
            runtime
                .tick(1_001 + u64::from(limit) * 1_000, &actor, &targets, &[])
                .as_slice(),
            [Intent::NavigateToRoam { .. }]
        ));
    }
}

#[test]
fn accepted_resource_actions_count_toward_the_same_source_limit() {
    // Arrange: a nearby corpse exercises AutoPeel's one-attempt boundary.
    let mut runtime = running(config(vec![activity(ActivityKind::Skin)]));
    let actor = player();
    let targets = [target(
        "corpse",
        "兔子",
        TargetCapability::SkinnableCorpse,
        1_010,
    )];
    let action_id = match runtime.tick(1, &actor, &targets, &[]).as_slice() {
        [Intent::ResourceAction {
            action_id,
            activity: ActivityKind::Skin,
            ..
        }] => *action_id,
        other => panic!("first peel: {other:?}"),
    };

    // Act: the ordinary resource command is accepted and completes.
    runtime.action_resolved(action_id, true, true, 2);
    let exhausted = runtime.tick(1_001, &actor, &targets, &[]);

    // Assert: source AutoPeel does not reacquire the same corpse with count 0.
    assert!(exhausted.is_empty(), "{exhausted:?}");
    assert!(runtime.target.is_none());
    assert!(matches!(
        runtime.tick(2_001, &actor, &targets, &[]).as_slice(),
        [Intent::NavigateToRoam { .. }]
    ));
}
