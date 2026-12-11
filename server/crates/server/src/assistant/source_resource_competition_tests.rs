use super::*;
use crate::world::World;
use xlqy3_shared::models::PlayerState;

const RESOURCES: [(ActivityKind, TargetCapability); 3] = [
    (ActivityKind::Skin, TargetCapability::SkinnableCorpse),
    (ActivityKind::Gather, TargetCapability::GatherNode),
    (ActivityKind::Mine, TargetCapability::MineNode),
];

// Exercise the production admitted callback, not the test-only tick clock.
fn callback(runtime: &mut Runtime, now: u64, targets: &[TargetObservation]) -> Vec<Intent> {
    runtime.medicine_tick(
        now,
        &Default::default(),
        &Default::default(),
        &Default::default(),
    );
    runtime.main_loop_tick(now, &player(), targets, &[skill("fire", 100)])
}

fn ready(kind: ActivityKind) -> Runtime {
    let mut runtime = running(config(vec![activity(kind), activity(ActivityKind::Combat)]));
    callback(&mut runtime, 0, &[]);
    runtime
}

fn cached_resource_disappears(
    kind: ActivityKind,
    capability: TargetCapability,
) -> (Runtime, TargetObservation) {
    let mut runtime = running(config(vec![activity(kind)]));
    callback(&mut runtime, 0, &[]);
    runtime.target = Some(TargetLease {
        entity_id: "resource-a".into(),
        activity: kind,
        acquired_at_ms: 0,
        last_observed_at_ms: 0,
    });
    let resource_b = target("resource-b", "资源乙", capability, 1_010);
    (runtime, resource_b)
}

macro_rules! cached_resource_loss_tests {
    ($same_callback:ident, $next_callback:ident, $kind:expr, $capability:expr) => {
        #[test]
        fn $same_callback() {
            // Arrange: source m_PeelNpc/m_GetNpc/m_DigNpc still names A,
            // which has vanished from the map list. B is already in range.
            let (mut runtime, resource_b) = cached_resource_disappears($kind, $capability);

            // Act: the first admitted OnNormal callback fails FindName(A).
            let intents = callback(&mut runtime, 1_000, &[resource_b]);

            // Assert: that resource branch clears A and returns false without
            // searching again for B in this callback. Later branches may roam.
            assert!(runtime.target.is_none(), "{intents:?}");
            assert!(
                !intents.iter().any(|intent| matches!(
                    intent,
                    Intent::ResourceAction { target_entity_id, .. }
                        if target_entity_id == "resource-b"
                )),
                "{intents:?}"
            );
        }

        #[test]
        fn $next_callback() {
            // Arrange: the previous OnNormal callback has cleared vanished A.
            // B remains visible and no resource command has completed for it.
            let (mut runtime, resource_b) = cached_resource_disappears($kind, $capability);
            callback(&mut runtime, 1_000, &[resource_b.clone()]);

            // Act: the next admitted callback may call GetNearest* for B.
            let intents = callback(&mut runtime, 2_000, &[resource_b]);

            // Assert: B is first acquired and worked on this later callback.
            assert_eq!(
                runtime.target.as_ref().map(|lease| lease.entity_id.as_str()),
                Some("resource-b"),
                "{intents:?}"
            );
            assert!(
                intents.iter().any(|intent| matches!(
                    intent,
                    Intent::ResourceAction {
                        activity,
                        target_entity_id,
                        ..
                    } if *activity == $kind && target_entity_id == "resource-b"
                )),
                "{intents:?}"
            );
        }
    };
}

cached_resource_loss_tests!(
    lost_cached_gather_does_not_take_visible_gather_this_callback,
    lost_cached_gather_takes_visible_gather_next_callback,
    ActivityKind::Gather,
    TargetCapability::GatherNode
);
cached_resource_loss_tests!(
    lost_cached_mine_does_not_take_visible_mine_this_callback,
    lost_cached_mine_takes_visible_mine_next_callback,
    ActivityKind::Mine,
    TargetCapability::MineNode
);
cached_resource_loss_tests!(
    lost_cached_skin_does_not_take_visible_skin_this_callback,
    lost_cached_skin_takes_visible_skin_next_callback,
    ActivityKind::Skin,
    TargetCapability::SkinnableCorpse
);

fn cached_resource_state_changes(
    kind: ActivityKind,
    capability: TargetCapability,
) -> (Runtime, TargetObservation, TargetObservation) {
    let (runtime, resource_b) = cached_resource_disappears(kind, capability);
    let mut resource_a = target("resource-a", "资源甲", capability, 1_010);
    if kind == ActivityKind::Skin {
        // The same source NPC remains in the list but is alive again.
        resource_a.capability = TargetCapability::Enemy;
        resource_a.source_dead = false;
        resource_a.life = 100;
    } else {
        // NPC_DIE is authoritative even if an HP snapshot remains positive.
        resource_a.source_dead = true;
        resource_a.life = 100;
    }
    (runtime, resource_a, resource_b)
}

macro_rules! cached_resource_state_change_tests {
    ($same_callback:ident, $next_callback:ident, $kind:expr, $capability:expr) => {
        #[test]
        fn $same_callback() {
            // Arrange: cached A remains in the source NPC list, but its state
            // now makes this resource action invalid. A valid B is nearby.
            let (mut runtime, resource_a, resource_b) =
                cached_resource_state_changes($kind, $capability);

            // Act: source AutoPeel/AutoGet/AutoDig checks cached A first.
            let intents = callback(&mut runtime, 1_000, &[resource_a, resource_b]);

            // Assert: clear A and return false; neither A nor B is worked on
            // by this resource branch until a later callback.
            assert!(runtime.target.is_none(), "{intents:?}");
            assert!(
                !intents.iter().any(|intent| matches!(intent, Intent::ResourceAction { .. })),
                "{intents:?}"
            );
        }

        #[test]
        fn $next_callback() {
            // Arrange: the state-change callback has cleared A; B remains
            // valid and visible when the next MainLoop callback arrives.
            let (mut runtime, resource_a, resource_b) =
                cached_resource_state_changes($kind, $capability);
            callback(&mut runtime, 1_000, &[resource_a.clone(), resource_b.clone()]);

            // Act
            let intents = callback(&mut runtime, 2_000, &[resource_a, resource_b]);

            // Assert: only B can be acquired for this resource kind.
            assert_eq!(
                runtime.target.as_ref().map(|lease| lease.entity_id.as_str()),
                Some("resource-b"),
                "{intents:?}"
            );
            assert!(
                intents.iter().any(|intent| matches!(
                    intent,
                    Intent::ResourceAction {
                        activity,
                        target_entity_id,
                        ..
                    } if *activity == $kind && target_entity_id == "resource-b"
                )),
                "{intents:?}"
            );
        }
    };
}

cached_resource_state_change_tests!(
    invalid_cached_gather_does_not_work_either_node_this_callback,
    invalid_cached_gather_acquires_valid_node_next_callback,
    ActivityKind::Gather,
    TargetCapability::GatherNode
);
cached_resource_state_change_tests!(
    invalid_cached_mine_does_not_work_either_node_this_callback,
    invalid_cached_mine_acquires_valid_node_next_callback,
    ActivityKind::Mine,
    TargetCapability::MineNode
);
cached_resource_state_change_tests!(
    invalid_cached_skin_does_not_work_either_node_this_callback,
    invalid_cached_skin_acquires_valid_corpse_next_callback,
    ActivityKind::Skin,
    TargetCapability::SkinnableCorpse
);

#[test]
fn lost_cached_skin_still_allows_gather_later_in_same_callback() {
    // Arrange: source OnNormal reaches AutoGet after AutoPeel clears its
    // vanished cached corpse. Another corpse does not get peeled yet.
    let (mut runtime, skin_b) =
        cached_resource_disappears(ActivityKind::Skin, TargetCapability::SkinnableCorpse);
    runtime
        .config
        .as_mut()
        .unwrap()
        .activities
        .push(activity(ActivityKind::Gather));
    let gather = target("gather", "药草", TargetCapability::GatherNode, 1_010);

    // Act
    let intents = callback(&mut runtime, 1_000, &[skin_b, gather]);

    // Assert
    assert!(
        matches!(
            intents.as_slice(),
            [Intent::ResourceAction {
                activity: ActivityKind::Gather,
                target_entity_id,
                ..
            }] if target_entity_id == "gather"
        ),
        "{intents:?}"
    );
}

#[test]
fn lost_cached_gather_still_allows_mine_later_in_same_callback() {
    // Arrange: source OnNormal reaches AutoDig after AutoGet clears its
    // vanished cached herb. A fresh herb must wait for the next callback.
    let (mut runtime, gather_b) =
        cached_resource_disappears(ActivityKind::Gather, TargetCapability::GatherNode);
    runtime
        .config
        .as_mut()
        .unwrap()
        .activities
        .push(activity(ActivityKind::Mine));
    let mine = target("mine", "铁矿", TargetCapability::MineNode, 1_010);

    // Act
    let intents = callback(&mut runtime, 1_000, &[gather_b, mine]);

    // Assert
    assert!(
        matches!(
            intents.as_slice(),
            [Intent::ResourceAction {
                activity: ActivityKind::Mine,
                target_entity_id,
                ..
            }] if target_entity_id == "mine"
        ),
        "{intents:?}"
    );
}

#[test]
fn nearer_attackable_enemy_defers_each_resource_on_the_real_callback() {
    for (kind, capability) in RESOURCES {
        // Arrange: Assistant.cpp AutoPeel/AutoGet/AutoDig use strict GetDistance <.
        let mut runtime = ready(kind);
        let targets = [
            target("resource", "资源", capability, 1_020),
            target("enemy", "强盗", TargetCapability::Enemy, 1_010),
        ];
        // Act
        let intents = callback(&mut runtime, 1_000, &targets);
        // Assert
        assert!(
            matches!(intents.as_slice(), [Intent::UseSkill { target_entity_id, .. }]
            if target_entity_id == "enemy"),
            "{kind:?}: {intents:?}"
        );
    }
}

#[test]
fn equal_integer_source_distance_keeps_resource_even_when_squared_distance_differs() {
    for (kind, capability) in RESOURCES {
        // Arrange: floor(sqrt(10000)) == floor(sqrt(10004)) == 100.
        let mut runtime = ready(kind);
        let mut resource = target("resource", "资源", capability, 1_100);
        resource.y += 1;
        let targets = [
            resource,
            target("enemy", "强盗", TargetCapability::Enemy, 1_100),
        ];
        // Act
        let intents = callback(&mut runtime, 1_000, &targets);
        // Assert
        assert!(
            matches!(intents.as_slice(), [Intent::ResourceAction { activity, .. }]
            if *activity == kind),
            "{kind:?}: {intents:?}"
        );
    }
}

#[test]
fn vertical_distance_uses_the_original_two_to_one_metric() {
    // Arrange: enemy dy=6 means distance 12, farther than resource dx=10.
    let mut runtime = ready(ActivityKind::Gather);
    let mut enemy = target("enemy", "强盗", TargetCapability::Enemy, 1_000);
    enemy.y += 6;
    let targets = [
        target("herb", "药草", TargetCapability::GatherNode, 1_010),
        enemy,
    ];
    // Act
    let intents = callback(&mut runtime, 1_000, &targets);
    // Assert
    assert!(matches!(
        intents.as_slice(),
        [Intent::ResourceAction { .. }]
    ));
}

#[test]
fn disabled_filtered_or_dead_enemy_does_not_suppress_resource_work() {
    for boundary in ["disabled", "filtered", "dead"] {
        // Arrange
        let mut runtime = ready(ActivityKind::Gather);
        let mut enemy = target("enemy", "强盗", TargetCapability::Enemy, 1_001);
        let combat = &mut runtime.config.as_mut().unwrap().activities[1];
        match boundary {
            "disabled" => combat.enabled = false,
            "filtered" => combat.filter.exclude_exact_names.push("强盗".into()),
            _ => enemy.life = 0,
        }
        let targets = [
            target("herb", "药草", TargetCapability::GatherNode, 1_020),
            enemy,
        ];
        // Act
        let intents = callback(&mut runtime, 1_000, &targets);
        // Assert
        assert!(
            matches!(intents.as_slice(), [Intent::ResourceAction { .. }]),
            "{boundary}: {intents:?}"
        );
    }
}

#[test]
fn enemy_ineligible_for_source_auto_attack_does_not_defer_gathering() {
    // Arrange: GetNearestNpc rejects this enemy through IsNpcCanBeAttack,
    // so AutoGet's nearer-enemy comparison cannot see it (Assistant.cpp:625-642,
    // 1155-1191, 1561-1568). It is not an attacker for GetAttackNpc either.
    let mut runtime = ready(ActivityKind::Gather);
    let herb = target("herb", "药草", TargetCapability::GatherNode, 1_020);
    let mut enemy = target("enemy", "强盗", TargetCapability::Enemy, 1_010);
    enemy.source_attack_eligible = false;
    enemy.targets_player = false;

    // Act
    let intents = callback(&mut runtime, 1_000, &[herb, enemy]);

    // Assert
    assert!(
        matches!(
            intents.as_slice(),
            [Intent::ResourceAction {
                activity: ActivityKind::Gather,
                target_entity_id,
                ..
            }] if target_entity_id == "herb"
        ),
        "{intents:?}"
    );
}

#[test]
fn pickup_keeps_its_source_priority_over_a_nearer_enemy() {
    // Arrange
    let mut runtime = ready(ActivityKind::Pickup);
    let targets = [
        target("drop", "物品", TargetCapability::PickupItem, 1_020),
        target("enemy", "强盗", TargetCapability::Enemy, 1_001),
    ];
    // Act
    let intents = callback(&mut runtime, 1_000, &targets);
    // Assert
    assert!(matches!(intents.as_slice(), [Intent::PickupItem { .. }]));
}

#[test]
fn source_attacker_preempts_resource_even_when_auto_combat_is_disabled() {
    // Arrange: AutoGet checks GetAttackNpc(0, 100) before the independently
    // configured "combine with auto combat" distance comparison.
    let mut runtime = running(config(vec![activity(ActivityKind::Gather)]));
    callback(&mut runtime, 0, &[]);
    let herb = target("herb", "药草", TargetCapability::GatherNode, 1_001);
    let mut attacker = target("attacker", "强盗", TargetCapability::Enemy, 1_050);
    attacker.targets_player = true;

    // Act
    let intents = callback(&mut runtime, 1_000, &[herb, attacker]);

    // Assert
    assert!(matches!(
        intents.as_slice(),
        [Intent::StandForResourceCounterattack { .. }, Intent::UseSkill {
            target_entity_id,
            ..
        }] if target_entity_id == "attacker"
    ));
}

#[test]
fn unavailable_resource_counterattack_falls_through_to_a_ready_support_skill() {
    // Arrange: AutoGet calls AutoUseSkill and returns false. When that attack
    // quick key cannot issue a command, OnNormal still reaches AutoSkill in
    // the same callback. Add the support slot after the priming callback so
    // this test observes only the counterattack callback's timer effects.
    let mut runtime = running(config(vec![activity(ActivityKind::Gather)]));
    callback(&mut runtime, 0, &[]);
    let mut support = runtime.config.as_ref().unwrap().attack_skills[0].clone();
    support.quick_slot = Some(6);
    runtime
        .config
        .as_mut()
        .unwrap()
        .support_skills
        .push(support);
    let herb = target("herb", "药草", TargetCapability::GatherNode, 1_001);
    let mut attacker = target("attacker", "强盗", TargetCapability::Enemy, 1_050);
    attacker.targets_player = true;
    runtime.medicine_tick(
        1_000,
        &Default::default(),
        &Default::default(),
        &Default::default(),
    );

    // Act: quick slot 0 names `fire`, which is absent from the observation;
    // quick slot 6 names `shield`, which is present and ready.
    let intents =
        runtime.main_loop_tick(1_000, &player(), &[herb, attacker], &[skill("shield", 100)]);

    // Assert
    assert!(
        matches!(
            intents.as_slice(),
            [Intent::StandForResourceCounterattack { .. }, Intent::UseSkill {
                target_entity_id,
                skill_id,
                ..
            }] if target_entity_id == "player" && skill_id == "shield"
        ),
        "{intents:?}"
    );
}

#[test]
fn unavailable_resource_counterattack_falls_through_to_random_move() {
    // Arrange: source AutoGet retains the herb name, but its false return lets
    // OnNormal reach RandomMove when neither support nor combat can act.
    let mut runtime = running(config(vec![activity(ActivityKind::Gather)]));
    callback(&mut runtime, 0, &[]);
    let herb = target("herb", "药草", TargetCapability::GatherNode, 1_001);
    let mut attacker = target("attacker", "强盗", TargetCapability::Enemy, 1_050);
    attacker.targets_player = true;
    runtime.medicine_tick(
        1_000,
        &Default::default(),
        &Default::default(),
        &Default::default(),
    );

    // Act
    let intents = runtime.main_loop_tick(1_000, &player(), &[herb, attacker], &[]);

    // Assert
    assert!(
        matches!(
            intents.as_slice(),
            [
                Intent::StandForResourceCounterattack { .. },
                Intent::NavigateToRoam { .. }
            ]
        ),
        "{intents:?}"
    );
}

#[test]
fn unavailable_resource_counterattack_falls_through_to_auto_attack_and_restores_cached_resource() {
    // Arrange: cache a distant herb first. The exact attacker triggers the
    // resource AutoUseSkill branch, but no observed skill can use quick key 0.
    // Combat remains enabled, so source OnNormal must continue to AutoAttack.
    let mut runtime = ready(ActivityKind::Gather);
    let cached = target("cached", "远处药草", TargetCapability::GatherNode, 1_500);
    callback(&mut runtime, 1_000, &[cached.clone()]);
    let resource_navigation = runtime.pending_navigation_id.expect("resource pursuit");
    let fresh = target("fresh", "近处药草", TargetCapability::GatherNode, 1_001);
    let mut attacker = target("attacker", "强盗", TargetCapability::Enemy, 1_050);
    attacker.targets_player = true;
    runtime.medicine_tick(
        2_000,
        &Default::default(),
        &Default::default(),
        &Default::default(),
    );

    // Act
    let intents = runtime.main_loop_tick(
        2_000,
        &player(),
        &[cached.clone(), fresh.clone(), attacker],
        &[],
    );

    // Assert: cancel the resource route and enter the independent AutoAttack
    // pursuit instead of continuing toward the herb.
    assert!(
        matches!(
            intents.as_slice(),
            [
                Intent::CancelNavigation { navigation_id, .. },
                Intent::StandForResourceCounterattack { .. },
                Intent::NavigateToEntity {
                    activity: ActivityKind::Combat,
                    target_entity_id,
                    ..
                }
            ] if *navigation_id == resource_navigation && target_entity_id == "attacker"
        ),
        "{intents:?}"
    );
    assert!(runtime.target.as_ref().is_some_and(|lease| {
        lease.activity == ActivityKind::Combat && lease.entity_id == "attacker"
    }));
    assert!(runtime
        .resource_resume_target
        .as_ref()
        .is_some_and(|lease| {
            lease.activity == ActivityKind::Gather && lease.entity_id == "cached"
        }));

    // Act: the attacker leaves the observation before the next admitted
    // callback; both the cached and a nearer fresh herb remain visible.
    let resumed = callback(&mut runtime, 3_000, &[cached, fresh]);

    // Assert: restore the exact cached source resource, not the newly nearer
    // candidate, matching the independent m_GetNpc/m_AttNpc source fields.
    assert!(
        matches!(
            resumed.as_slice(),
            [Intent::NavigateToEntity {
                activity: ActivityKind::Gather,
                target_entity_id,
                ..
            }] if target_entity_id == "cached"
        ),
        "{resumed:?}"
    );
}

#[test]
fn cached_resource_uses_source_shared_attempt_count_after_intervening_combat() {
    // Arrange: AutoGet caches a distant herb after four previous attempts.
    // A nearby attacker makes AutoUseSkill unavailable, so OnNormal enters
    // AutoAttack while the original m_GetNpc name remains cached.
    let mut runtime = ready(ActivityKind::Gather);
    let herb = target("herb", "药草", TargetCapability::GatherNode, 1_500);
    callback(&mut runtime, 1_000, &[herb.clone()]);
    for _ in 0..4 {
        runtime.record_resource_attempt();
    }
    let mut attacker = target("attacker", "强盗", TargetCapability::Enemy, 1_050);
    attacker.targets_player = true;
    runtime.medicine_tick(
        2_000,
        &Default::default(),
        &Default::default(),
        &Default::default(),
    );
    let switched = runtime.main_loop_tick(2_000, &player(), &[herb.clone(), attacker.clone()], &[]);
    assert!(
        switched
            .iter()
            .any(|intent| matches!(intent, Intent::NavigateToEntity {
        activity: ActivityKind::Combat, target_entity_id, ..
    } if target_entity_id == "attacker")),
        "{switched:?}"
    );
    assert!(runtime.resource_resume_target.is_some());

    // Act: source AutoAttack resets the ONE m_AttackCount on acquisition and
    // increments it for the admitted attack. Once the enemy disappears, the
    // cached herb resumes and is within reach of the walked player.
    attacker.targets_player = false;
    let attack = callback(&mut runtime, 3_000, &[herb.clone(), attacker]);
    let attack_id = attack
        .iter()
        .find_map(|intent| match intent {
            Intent::UseSkill {
                action_id,
                target_entity_id,
                ..
            } if target_entity_id == "attacker" => Some(*action_id),
            _ => None,
        })
        .expect("source attack must be admitted");
    runtime.action_resolved(attack_id, true, true, 3_000);
    let mut arrived = player();
    arrived.x = 1_480;
    runtime.medicine_tick(
        4_000,
        &Default::default(),
        &Default::default(),
        &Default::default(),
    );
    let first = runtime.main_loop_tick(4_000, &arrived, &[herb.clone()], &[skill("fire", 100)]);
    let resource_id = first
        .iter()
        .find_map(|intent| match intent {
            Intent::ResourceAction {
                action_id,
                target_entity_id,
                ..
            } if target_entity_id == "herb" => Some(*action_id),
            _ => None,
        })
        .expect("cached herb should resume");
    runtime.action_resolved(resource_id, true, true, 4_000);
    runtime.medicine_tick(
        5_000,
        &Default::default(),
        &Default::default(),
        &Default::default(),
    );
    let second = runtime.main_loop_tick(5_000, &arrived, &[herb], &[skill("fire", 100)]);

    // Assert: two herb attempts after one attack stay below AutoGet's limit 5.
    // Keeping a separate pre-combat resource counter would exhaust the herb.
    assert!(
        second
            .iter()
            .any(|intent| matches!(intent, Intent::ResourceAction {
        target_entity_id, ..
    } if target_entity_id == "herb")),
        "{second:?}"
    );
}

#[test]
fn retained_combat_counterattack_spends_the_shared_count_before_gather_resumes() {
    // Arrange: a blocked herb is cached, then AutoAttack acquires a nearby
    // attacker with an empty F1 key. Its rejected DoRun leaves m_AttackCount=1
    // and the cached herb name intact. The next callback has F1 assigned.
    let mut runtime = ready(ActivityKind::Gather);
    runtime.config.as_mut().unwrap().attack_skills[0].min_interval_ms = 1_000;
    let herb = target("herb", "药草", TargetCapability::GatherNode, 1_500);
    let resource_route = callback(&mut runtime, 1_000, &[herb.clone()]);
    let resource_navigation_id = resource_route
        .iter()
        .find_map(|intent| match intent {
            Intent::NavigateToEntity {
                navigation_id,
                activity: ActivityKind::Gather,
                ..
            } => Some(*navigation_id),
            _ => None,
        })
        .expect("initial herb route");
    runtime.navigation_rejected(resource_navigation_id);
    let mut attacker = target("attacker", "强盗", TargetCapability::Enemy, 1_050);
    attacker.targets_player = true;
    let mut unbound = player();
    unbound.quick_skill_ids[0].clear();
    runtime.medicine_tick(
        2_000,
        &Default::default(),
        &Default::default(),
        &Default::default(),
    );
    let combat_route = runtime.main_loop_tick(
        2_000,
        &unbound,
        &[herb.clone(), attacker.clone()],
        &[skill("fire", 100)],
    );
    let combat_navigation_id = combat_route
        .iter()
        .find_map(|intent| match intent {
            Intent::NavigateToEntity {
                navigation_id,
                activity: ActivityKind::Combat,
                target_entity_id,
                ..
            } if target_entity_id == "attacker" => Some(*navigation_id),
            _ => None,
        })
        .expect("blocked combat route");
    runtime.navigation_rejected(combat_navigation_id);
    assert_eq!(runtime.source_attempt_count, 1);
    assert_eq!(
        runtime.target.as_ref().unwrap().activity,
        ActivityKind::Combat
    );
    assert_eq!(
        runtime.resource_resume_target.as_ref().unwrap().entity_id,
        "herb"
    );
    runtime.medicine_tick(
        3_000,
        &Default::default(),
        &Default::default(),
        &Default::default(),
    );

    // Act: AutoGet queues a cast at the attacker. Source OnNormal still
    // reaches AutoAttack, whose second F1 attempt is unavailable in this
    // callback; the second DoRun must be attempted against the live world.
    let counterattack = runtime.main_loop_tick(
        3_000,
        &player(),
        &[herb.clone(), attacker],
        &[skill("fire", 100)],
    );

    // Assert: the first failed route is counted, but the second is not
    // inferred from stale coordinates. Only its authoritative rejection
    // increments the one source m_AttackCount.
    let (retry_navigation_id, counterattack_id) = match counterattack.as_slice() {
        [Intent::StandForResourceCounterattack { .. }, Intent::NavigateToEntity {
            navigation_id,
            activity: ActivityKind::Combat,
            target_entity_id: route_target,
            ..
        }, Intent::UseSkill {
            action_id,
            target_entity_id: skill_target,
            ..
        }] if route_target == "attacker" && skill_target == "attacker" => {
            (*navigation_id, *action_id)
        }
        other => panic!("resource counterattack: {other:?}"),
    };
    assert_eq!(runtime.source_attempt_count, 1);
    runtime.navigation_rejected(retry_navigation_id);
    assert_eq!(runtime.source_attempt_count, 2);
    runtime.action_resolved(counterattack_id, true, true, 3_000);
    for (index, now) in [4_000, 5_000, 6_000].into_iter().enumerate() {
        let route = callback(&mut runtime, now, &[herb.clone()]);
        let navigation_id = match route.as_slice() {
            [Intent::NavigateToEntity {
                navigation_id,
                activity: ActivityKind::Gather,
                target_entity_id,
                ..
            }] if target_entity_id == "herb" => *navigation_id,
            other => panic!("resumed herb route {index}: {other:?}"),
        };
        runtime.navigation_rejected(navigation_id);
    }
    assert_eq!(runtime.source_attempt_count, 5);
    let exhausted = callback(&mut runtime, 7_000, &[herb]);
    assert!(
        exhausted.is_empty(),
        "unexpected fourth herb route: {exhausted:?}"
    );
    assert!(runtime.ignored_resource_targets.contains("herb"));
}

#[test]
fn changed_combat_run_observation_issues_a_fresh_dorun_and_counts_only_its_result() {
    for change in ["player-position", "target-position", "map", "state"] {
        // Arrange: the prior combat DoRun was rejected at one exact snapshot.
        let mut runtime = ready(ActivityKind::Gather);
        runtime.config.as_mut().unwrap().attack_skills[0].min_interval_ms = 1_000;
        runtime.pending_navigation_id = None;
        runtime.phase = Phase::SelectingSkill;
        runtime.target = Some(TargetLease {
            entity_id: "attacker".into(),
            activity: ActivityKind::Combat,
            acquired_at_ms: 0,
            last_observed_at_ms: 0,
        });
        runtime.resource_resume_target = Some(TargetLease {
            entity_id: "herb".into(),
            activity: ActivityKind::Gather,
            acquired_at_ms: 0,
            last_observed_at_ms: 0,
        });
        runtime.source_attempt_count = 1;
        runtime.combat_run_snapshot = Some(CombatRunSnapshot {
            navigation_id: 7,
            map_id: "武夷山".into(),
            player_position: (1_000, 1_000),
            player_state: (true, false, false),
            target_entity_id: "attacker".into(),
            target_position: (1_050, 1_000),
            rejected: true,
        });
        let herb = target("herb", "药草", TargetCapability::GatherNode, 1_500);
        let mut attacker = target("attacker", "强盗", TargetCapability::Enemy, 1_050);
        attacker.targets_player = true;
        let mut actor = player();
        match change {
            "player-position" => actor.x += 1,
            "target-position" => attacker.x += 1,
            "map" => actor.map_id = "杭州城".into(),
            "state" => actor.mounted = true,
            _ => unreachable!(),
        }
        runtime.medicine_tick(
            1_000,
            &Default::default(),
            &Default::default(),
            &Default::default(),
        );

        // Act
        let intents =
            runtime.main_loop_tick(1_000, &actor, &[herb, attacker], &[skill("fire", 100)]);

        // Assert: old blocked coordinates cannot decide this DoRun. A new
        // route is issued and only its authoritative result can spend count.
        let navigation_id = match intents.as_slice() {
            [Intent::StandForResourceCounterattack { .. }, Intent::NavigateToEntity { navigation_id, .. }, Intent::UseSkill { .. }] => {
                *navigation_id
            }
            _ => panic!("{change}: {intents:?}"),
        };
        assert_eq!(runtime.source_attempt_count, 1, "{change}");
        assert!(runtime.combat_run_snapshot.is_none(), "{change}");
        runtime.navigation_reached(navigation_id);
        assert_eq!(runtime.source_attempt_count, 1, "{change}");
    }
}

#[test]
fn new_combat_target_resets_shared_count_before_the_same_callback_dorun() {
    // Arrange: source m_GetNpc is cached with several failed attempts. F1 is
    // consumed by AutoGet's counterattack; AutoAttack then acquires m_AttNpc.
    let mut runtime = ready(ActivityKind::Gather);
    runtime.config.as_mut().unwrap().attack_skills[0].min_interval_ms = 1_000;
    runtime.target = Some(TargetLease {
        entity_id: "herb".into(),
        activity: ActivityKind::Gather,
        acquired_at_ms: 0,
        last_observed_at_ms: 0,
    });
    runtime.source_attempt_count = 3;
    let herb = target("herb", "药草", TargetCapability::GatherNode, 1_500);
    let mut attacker = target("attacker", "强盗", TargetCapability::Enemy, 1_050);
    attacker.targets_player = true;

    // Act
    let intents = callback(&mut runtime, 1_000, &[herb, attacker]);

    // Assert: a newly named m_AttNpc resets the one counter before DoRun;
    // the resource name remains cached and only a real rejection spends one.
    let navigation_id = match intents.as_slice() {
        [Intent::StandForResourceCounterattack { .. }, Intent::NavigateToEntity {
            navigation_id,
            activity: ActivityKind::Combat,
            target_entity_id: route_target,
            ..
        }, Intent::UseSkill {
            target_entity_id: cast_target,
            ..
        }] if route_target == "attacker" && cast_target == "attacker" => *navigation_id,
        _ => panic!("{intents:?}"),
    };
    assert_eq!(runtime.source_attempt_count, 0);
    assert_eq!(runtime.target.as_ref().unwrap().entity_id, "attacker");
    assert_eq!(
        runtime.resource_resume_target.as_ref().unwrap().entity_id,
        "herb"
    );
    runtime.navigation_rejected(navigation_id);
    assert_eq!(runtime.source_attempt_count, 1);
}

#[test]
fn rejected_queued_magic_does_not_recount_the_second_dorun() {
    // Arrange: a retained combat lease already spent one source attempt.
    let mut runtime = ready(ActivityKind::Gather);
    runtime.config.as_mut().unwrap().attack_skills[0].min_interval_ms = 1_000;
    runtime.target = Some(TargetLease {
        entity_id: "attacker".into(),
        activity: ActivityKind::Combat,
        acquired_at_ms: 0,
        last_observed_at_ms: 0,
    });
    runtime.resource_resume_target = Some(TargetLease {
        entity_id: "herb".into(),
        activity: ActivityKind::Gather,
        acquired_at_ms: 0,
        last_observed_at_ms: 0,
    });
    runtime.source_attempt_count = 1;
    let herb = target("herb", "药草", TargetCapability::GatherNode, 1_500);
    let mut attacker = target("attacker", "强盗", TargetCapability::Enemy, 1_050);
    attacker.targets_player = true;

    // Act: DoRun fails, then the already queued Magic is rejected separately.
    let intents = callback(&mut runtime, 1_000, &[herb, attacker]);
    let (navigation_id, action_id) = match intents.as_slice() {
        [Intent::StandForResourceCounterattack { .. }, Intent::NavigateToEntity { navigation_id, .. }, Intent::UseSkill { action_id, .. }] => {
            (*navigation_id, *action_id)
        }
        _ => panic!("{intents:?}"),
    };
    runtime.navigation_rejected(navigation_id);
    runtime.action_resolved(action_id, false, false, 1_000);

    // Assert: the failed DoRun alone spends one m_AttackCount; the skill
    // outcome does not replay or erase it.
    assert_eq!(runtime.source_attempt_count, 2);
    assert_eq!(runtime.target.as_ref().unwrap().entity_id, "attacker");
    assert_eq!(
        runtime.resource_resume_target.as_ref().unwrap().entity_id,
        "herb"
    );
}

#[test]
fn running_retained_combat_target_stands_then_replans_before_queued_magic() {
    // Arrange: source AutoGet is entered while an earlier m_AttNpc chase is
    // still running. DoStand must retire that run before the second DoRun.
    let mut runtime = ready(ActivityKind::Gather);
    runtime.config.as_mut().unwrap().attack_skills[0].min_interval_ms = 1_000;
    runtime.target = Some(TargetLease {
        entity_id: "attacker".into(),
        activity: ActivityKind::Combat,
        acquired_at_ms: 0,
        last_observed_at_ms: 0,
    });
    runtime.resource_resume_target = Some(TargetLease {
        entity_id: "herb".into(),
        activity: ActivityKind::Gather,
        acquired_at_ms: 0,
        last_observed_at_ms: 0,
    });
    runtime.pending_navigation_id = Some(7);
    runtime.next_navigation_id = 7;
    runtime.phase = Phase::Pursuing;
    runtime.source_attempt_count = 1;
    let herb = target("herb", "药草", TargetCapability::GatherNode, 1_500);
    let mut attacker = target("attacker", "强盗", TargetCapability::Enemy, 1_050);
    attacker.targets_player = true;
    let mut actor = player();
    actor.cast_prepared = false;
    runtime.medicine_tick(
        1_000,
        &Default::default(),
        &Default::default(),
        &Default::default(),
    );

    // Act
    let intents = runtime.main_loop_tick(1_000, &actor, &[herb, attacker], &[skill("fire", 100)]);

    // Assert: source DoStand precedes the fresh DoRun and the queued spell;
    // neither the old rejected snapshot nor Run-state retarget counts failure.
    let navigation_id = match intents.as_slice() {
        [Intent::CancelNavigation {
            navigation_id: old, ..
        }, Intent::StandForResourceCounterattack { .. }, Intent::NavigateToEntity {
            navigation_id,
            activity: ActivityKind::Combat,
            ..
        }, Intent::UseSkill {
            target_entity_id, ..
        }] if *old == 7 && target_entity_id == "attacker" => *navigation_id,
        _ => panic!("{intents:?}"),
    };
    assert_ne!(navigation_id, 7);
    assert_eq!(runtime.source_attempt_count, 1);
    runtime.navigation_rejected(navigation_id);
    assert_eq!(runtime.source_attempt_count, 2);
}

#[test]
fn support_skill_overwrites_queued_resource_magic_before_auto_attack() {
    // Arrange: source AutoSkill runs after AutoGet returned false. Both
    // commands use one KmNpc::DoCommand slot, so support Magic wins.
    let mut runtime = ready(ActivityKind::Gather);
    runtime.config.as_mut().unwrap().attack_skills[0].min_interval_ms = 1_000;
    let mut support = runtime.config.as_ref().unwrap().attack_skills[0].clone();
    support.quick_slot = Some(6);
    runtime
        .config
        .as_mut()
        .unwrap()
        .support_skills
        .push(support);
    let herb = target("herb", "药草", TargetCapability::GatherNode, 1_500);
    let mut attacker = target("attacker", "强盗", TargetCapability::Enemy, 1_050);
    attacker.targets_player = true;
    runtime.medicine_tick(
        1_000,
        &Default::default(),
        &Default::default(),
        &Default::default(),
    );

    // Act
    let intents = runtime.main_loop_tick(
        1_000,
        &player(),
        &[herb, attacker],
        &[skill("fire", 100), skill("shield", 100)],
    );

    // Assert: AutoSkill returns true, so AutoAttack never issues DoRun.
    assert!(
        matches!(intents.as_slice(), [Intent::StandForResourceCounterattack { .. }, Intent::UseSkill {
        target_entity_id, skill_id, ..
    }] if target_entity_id == "player" && skill_id == "shield"),
        "{intents:?}"
    );
    assert_eq!(runtime.source_attempt_count, 0);
}

#[test]
fn second_ready_attack_slot_overwrites_queued_resource_magic() {
    // Arrange: AutoGet consumes F1. AutoAttack still finds F2 ready within
    // 400 source units and replaces the pending command rather than DoRun.
    let mut runtime = ready(ActivityKind::Gather);
    runtime.config.as_mut().unwrap().attack_skills[0].min_interval_ms = 1_000;
    let mut second = runtime.config.as_ref().unwrap().attack_skills[0].clone();
    second.quick_slot = Some(1);
    runtime.config.as_mut().unwrap().attack_skills.push(second);
    let herb = target("herb", "药草", TargetCapability::GatherNode, 1_500);
    let mut attacker = target("attacker", "强盗", TargetCapability::Enemy, 1_050);
    attacker.targets_player = true;
    runtime.medicine_tick(
        1_000,
        &Default::default(),
        &Default::default(),
        &Default::default(),
    );

    // Act
    let intents = runtime.main_loop_tick(
        1_000,
        &player(),
        &[herb, attacker],
        &[skill("fire", 100), skill("learned-server-skill", 100)],
    );

    // Assert: only final NPC_MAGIC remains in the one source command slot.
    assert!(
        matches!(intents.as_slice(), [Intent::StandForResourceCounterattack { .. }, Intent::UseSkill {
        target_entity_id, skill_id, ..
    }] if target_entity_id == "attacker" && skill_id == "learned-server-skill"),
        "{intents:?}"
    );
    assert_eq!(runtime.source_attempt_count, 1);
}

#[test]
fn pickup_keeps_source_priority_over_resource_counterattack() {
    // Arrange: AutoPickItem precedes AutoPeel/AutoGet/AutoDig, where the
    // source GetAttackNpc counterattack checks live.
    let mut runtime = running(config(vec![
        activity(ActivityKind::Pickup),
        activity(ActivityKind::Gather),
    ]));
    callback(&mut runtime, 0, &[]);
    let drop = target("drop", "物品", TargetCapability::PickupItem, 1_001);
    let herb = target("herb", "药草", TargetCapability::GatherNode, 1_002);
    let mut attacker = target("attacker", "强盗", TargetCapability::Enemy, 1_003);
    attacker.targets_player = true;

    // Act
    let intents = callback(&mut runtime, 1_000, &[drop, herb, attacker]);

    // Assert
    assert!(matches!(intents.as_slice(), [Intent::PickupItem { .. }]));
}

#[test]
fn newly_visible_pickup_preempts_a_cached_resource_and_its_counterattack() {
    // Arrange: cache a distant resource first, matching m_GetNpc/m_DigNpc.
    let mut runtime = running(config(vec![
        activity(ActivityKind::Pickup),
        activity(ActivityKind::Gather),
    ]));
    callback(&mut runtime, 0, &[]);
    let herb = target("herb", "药草", TargetCapability::GatherNode, 1_500);
    callback(&mut runtime, 1_000, &[herb.clone()]);
    let navigation_id = runtime.pending_navigation_id.expect("resource pursuit");
    let drop = target("drop", "物品", TargetCapability::PickupItem, 1_001);
    let mut attacker = target("attacker", "强盗", TargetCapability::Enemy, 1_050);
    attacker.targets_player = true;

    // Act
    let intents = callback(&mut runtime, 2_000, &[drop, herb, attacker]);

    // Assert: AutoPickItem precedes all three resource functions, including
    // their counterattack branch, even when a resource name is already cached.
    assert!(
        matches!(
            intents.as_slice(),
            [
                Intent::CancelNavigation {
                    navigation_id: cancelled,
                    ..
                },
                Intent::PickupItem { drop_id, .. }
            ] if *cancelled == navigation_id && drop_id == "drop"
        ),
        "{intents:?}"
    );
}

#[test]
fn resource_counterattack_requires_the_exact_player_object_and_source_distance_boundary() {
    for (targets_player, attacker_x, expected_attack) in [
        (false, 1_050, false),
        (true, 1_100, true),
        (true, 1_101, false),
    ] {
        // Arrange
        let mut runtime = running(config(vec![activity(ActivityKind::Gather)]));
        callback(&mut runtime, 0, &[]);
        let herb = target("herb", "药草", TargetCapability::GatherNode, 1_001);
        let mut attacker = target("attacker", "强盗", TargetCapability::Enemy, attacker_x);
        attacker.targets_player = targets_player;

        // Act
        let intents = callback(&mut runtime, 1_000, &[herb, attacker]);

        // Assert
        assert_eq!(
            intents.iter().any(|intent| matches!(
                intent,
                Intent::UseSkill {
                    target_entity_id,
                    ..
                } if target_entity_id == "attacker"
            )),
            expected_attack,
            "targets_player={targets_player} attacker_x={attacker_x} intents={intents:?}"
        );
    }
}

#[test]
fn world_observation_projects_the_source_player_object_relationship() {
    // Arrange
    let mut world = World::new(
        std::collections::HashMap::from([(
            "enemy".into(),
            xlqy3_shared::models::NpcTemplate {
                name: "强盗".into(),
                life_max: 100,
                ..Default::default()
            },
        )]),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    world.spawn_map("测试", &[("enemy".into(), 1, 1_050, 1_000)]);
    let npc = &mut world.maps.get_mut("测试").unwrap().npcs[0];
    npc.entity_kind = xlqy3_shared::models::EntityKind::Enemy;
    npc.interaction = xlqy3_shared::models::EntityInteraction::PassiveAttack;
    npc.target_player = "玩家".into();
    npc.target_kind = xlqy3_shared::models::NpcTargetKind::Player;
    let player = PlayerState {
        name: "玩家".into(),
        location: xlqy3_shared::models::PlayerLocation { map: "测试".into(), x: 1_000, y: 1_000, ..Default::default() },
        ..Default::default()
    };

    // Act
    let observed = observe_world(&player, &world);

    // Assert
    assert_eq!(observed.targets.len(), 1);
    assert!(observed.targets[0].targets_player);
}

#[test]
fn nearer_enemy_interrupts_resource_pursuit() {
    for (kind, capability) in RESOURCES {
        // Arrange: resource walking still runs OnNormal; actual resource work does not.
        let mut runtime = ready(kind);
        let resource = target("resource", "资源", capability, 1_500);
        callback(&mut runtime, 1_000, &[resource.clone()]);
        let navigation = runtime.pending_navigation_id.expect("resource pursuit");
        let targets = [
            resource,
            target("enemy", "强盗", TargetCapability::Enemy, 1_010),
        ];
        // Act
        let intents = callback(&mut runtime, 2_000, &targets);
        // Assert
        assert!(
            matches!(intents.as_slice(), [Intent::CancelNavigation { navigation_id, .. },
            Intent::UseSkill { target_entity_id, .. }]
            if *navigation_id == navigation && target_entity_id == "enemy"),
            "{kind:?}: {intents:?}"
        );
    }
}

#[test]
fn pending_resource_action_is_not_interrupted_by_a_nearer_enemy() {
    // Arrange
    let mut runtime = ready(ActivityKind::Gather);
    let herb = target("herb", "药草", TargetCapability::GatherNode, 1_020);
    callback(&mut runtime, 1_000, &[herb.clone()]);
    let action = runtime.pending_action_id;
    assert!(action.is_some());
    // Act
    let intents = callback(
        &mut runtime,
        2_000,
        &[
            herb,
            target("enemy", "强盗", TargetCapability::Enemy, 1_001),
        ],
    );
    // Assert
    assert!(intents.is_empty());
    assert_eq!(runtime.pending_action_id, action);
}

#[test]
fn lost_active_resource_cancels_before_a_nearby_attacker_can_cast() {
    for (kind, capability) in RESOURCES {
        // Arrange: all three source progress callbacks check FindName before
        // GetAttackNpc, even when the attacker already targets the player.
        let mut runtime = ready(kind);
        let resource = target("resource", "资源", capability, 1_020);
        let started = callback(&mut runtime, 1_000, &[resource]);
        let resource_action_id = match started.as_slice() {
            [Intent::ResourceAction {
                action_id,
                activity,
                ..
            }] if *activity == kind => *action_id,
            other => panic!("{kind:?} did not start: {other:?}"),
        };
        let mut actor = player();
        actor.casting_or_gathering = true;
        actor.pending_resource_target_presence = Some(("resource".into(), false));
        let mut attacker = target("attacker", "强盗", TargetCapability::Enemy, 1_050);
        attacker.targets_player = true;
        runtime.medicine_tick(
            2_000,
            &Default::default(),
            &Default::default(),
            &Default::default(),
        );

        // Act
        let intents = runtime.main_loop_tick(2_000, &actor, &[attacker], &[skill("fire", 100)]);

        // Assert: this callback only stands; it cannot begin a new spell.
        assert!(
            matches!(
                intents.as_slice(),
                [Intent::CancelResourceAction { action_id, .. }] if *action_id == resource_action_id
            ),
            "{kind:?}: {intents:?}"
        );
        assert!(runtime.pending_action_id.is_none(), "{kind:?}");
        assert!(runtime.target.is_none(), "{kind:?}");
    }
}

#[test]
fn present_resource_does_not_cancel_its_active_progress_when_new_selection_is_ineligible() {
    for (kind, capability) in RESOURCES {
        // Arrange: the NPC still exists in the source list, but a filtered
        // candidate observation no longer contains it.
        let mut runtime = ready(kind);
        let resource = target("resource", "资源", capability, 1_020);
        callback(&mut runtime, 1_000, &[resource]);
        let action_id = runtime.pending_action_id.expect("resource action");
        let mut actor = player();
        actor.casting_or_gathering = true;
        actor.pending_resource_target_presence = Some(("resource".into(), true));
        runtime.medicine_tick(
            2_000,
            &Default::default(),
            &Default::default(),
            &Default::default(),
        );

        // Act
        let intents = runtime.main_loop_tick(2_000, &actor, &[], &[]);

        // Assert: the ordinary completion callback remains authoritative.
        assert!(intents.is_empty(), "{kind:?}: {intents:?}");
        assert_eq!(runtime.pending_action_id, Some(action_id), "{kind:?}");
    }
}

#[test]
fn exact_source_attacker_cancels_an_active_resource_action_before_counterattacking() {
    for (kind, capability) in RESOURCES {
        // Arrange: OnGetItem/OnDigItem/OnPeelItem all recheck
        // GetAttackNpc(0, 100) while the source progress timer is active.
        let mut runtime = ready(kind);
        let resource = target("resource", "资源", capability, 1_020);
        callback(&mut runtime, 1_000, &[resource.clone()]);
        let resource_action_id = runtime.pending_action_id.expect("resource action");
        let mut actor = player();
        actor.casting_or_gathering = true;
        let mut attacker = target("attacker", "强盗", TargetCapability::Enemy, 1_050);
        attacker.targets_player = true;
        runtime.medicine_tick(
            2_000,
            &Default::default(),
            &Default::default(),
            &Default::default(),
        );

        // Act
        let intents =
            runtime.main_loop_tick(2_000, &actor, &[resource, attacker], &[skill("fire", 100)]);

        // Assert: the ordinary Stand cancellation must precede the new spell.
        assert!(
            matches!(
                intents.as_slice(),
                [
                    Intent::CancelResourceAction { action_id, .. },
                    Intent::UseSkill {
                        target_entity_id,
                        ..
                    }
                ] if *action_id == resource_action_id && target_entity_id == "attacker"
            ),
            "{kind:?}: {intents:?}"
        );
    }
}

#[test]
fn exact_source_attacker_still_cancels_active_resource_when_no_attack_slot_is_ready() {
    // Arrange
    let mut runtime = ready(ActivityKind::Gather);
    let herb = target("herb", "药草", TargetCapability::GatherNode, 1_020);
    callback(&mut runtime, 1_000, &[herb.clone()]);
    let resource_action_id = runtime.pending_action_id.expect("resource action");
    let mut actor = player();
    actor.casting_or_gathering = true;
    let mut attacker = target("attacker", "强盗", TargetCapability::Enemy, 1_050);
    attacker.targets_player = true;
    runtime.medicine_tick(
        2_000,
        &Default::default(),
        &Default::default(),
        &Default::default(),
    );

    // Act: no observed skills means AutoUseSkill cannot queue a command.
    let intents = runtime.main_loop_tick(2_000, &actor, &[herb, attacker], &[]);

    // Assert: source DoStand happens before AutoUseSkill and therefore still
    // retires the progress bar even when every attack slot is unavailable.
    assert!(matches!(
        intents.as_slice(),
        [Intent::CancelResourceAction { action_id, .. }]
            if *action_id == resource_action_id
    ));
    assert!(runtime.pending_action_id.is_none());
}

#[test]
fn completed_resource_counterattack_keeps_the_cached_source_resource_target() {
    // Arrange
    let mut runtime = running(config(vec![activity(ActivityKind::Gather)]));
    callback(&mut runtime, 0, &[]);
    let herb = target("herb", "药草", TargetCapability::GatherNode, 1_020);
    let mut attacker = target("attacker", "强盗", TargetCapability::Enemy, 1_050);
    attacker.targets_player = true;
    let attack = callback(&mut runtime, 1_000, &[herb.clone(), attacker]);
    let action_id = match attack.as_slice() {
        [Intent::StandForResourceCounterattack { .. }, Intent::UseSkill { action_id, .. }] => {
            *action_id
        }
        _ => panic!("counterattack skill: {attack:?}"),
    };

    // Act
    runtime.action_resolved(action_id, true, true, 1_000);
    let resumed = callback(&mut runtime, 2_000, &[herb]);

    // Assert: Assistant.cpp leaves m_GetNpc intact across this attack.
    assert!(
        matches!(
            resumed.as_slice(),
            [Intent::ResourceAction {
                target_entity_id,
                ..
            }] if target_entity_id == "herb"
        ),
        "{resumed:?}"
    );
}

#[test]
fn deferring_gather_still_allows_a_closer_mine_before_combat() {
    // Arrange: AutoGet returns false, then OnNormal still calls AutoDig.
    let mut runtime = ready(ActivityKind::Gather);
    runtime
        .config
        .as_mut()
        .unwrap()
        .activities
        .push(activity(ActivityKind::Mine));
    let targets = [
        target("herb", "药草", TargetCapability::GatherNode, 1_030),
        target("enemy", "强盗", TargetCapability::Enemy, 1_020),
        target("ore", "矿石", TargetCapability::MineNode, 1_010),
    ];
    // Act
    let intents = callback(&mut runtime, 1_000, &targets);
    // Assert
    assert!(matches!(intents.as_slice(), [Intent::ResourceAction {
        activity: ActivityKind::Mine, target_entity_id, .. }] if target_entity_id == "ore"));
}

#[test]
fn new_nearby_resource_does_not_bypass_cached_resource_deferral() {
    // Arrange: source AutoGet compares the cached herb, not a fresh nearest herb.
    let mut runtime = ready(ActivityKind::Gather);
    let cached = target("cached", "药草", TargetCapability::GatherNode, 1_500);
    callback(&mut runtime, 1_000, &[cached.clone()]);
    let targets = [
        cached,
        target("fresh", "药草", TargetCapability::GatherNode, 1_001),
        target("enemy", "强盗", TargetCapability::Enemy, 1_010),
    ];
    // Act
    let intents = callback(&mut runtime, 2_000, &targets);
    // Assert
    assert!(
        matches!(intents.as_slice(), [Intent::CancelNavigation { .. },
        Intent::UseSkill { target_entity_id, .. }] if target_entity_id == "enemy")
    );
}

fn ordinary_enemy_defers_cached_resource(
    kind: ActivityKind,
    capability: TargetCapability,
) -> (Runtime, TargetObservation, TargetObservation) {
    let mut runtime = ready(kind);
    let cached = target("cached", "资源甲", capability, 1_500);
    let fresh = target("fresh", "资源乙", capability, 1_001);
    let enemy = target("enemy", "强盗", TargetCapability::Enemy, 1_300);
    let first = callback(&mut runtime, 1_000, &[cached.clone()]);
    assert!(matches!(
        first.as_slice(),
        [Intent::NavigateToEntity { activity, target_entity_id, .. }]
            if *activity == kind && target_entity_id == "cached"
    ));
    let previous_navigation = runtime.pending_navigation_id.unwrap();
    let deferred = callback(&mut runtime, 2_000, &[cached.clone(), fresh.clone(), enemy]);
    assert!(
        matches!(
            deferred.as_slice(),
            [Intent::CancelNavigation { navigation_id, .. },
             Intent::NavigateToEntity { activity: ActivityKind::Combat, target_entity_id, .. }]
                if *navigation_id == previous_navigation && target_entity_id == "enemy"
        ),
        "{deferred:?}"
    );
    assert_eq!(runtime.target.as_ref().unwrap().entity_id, "enemy");
    (runtime, cached, fresh)
}

#[test]
fn ordinary_nearer_enemy_deferral_keeps_cached_gather_name() {
    // Arrange: source AutoGet has named A, while B is nearer and an eligible
    // enemy appears between the player and A. It must still attack the enemy.
    let mut runtime = ready(ActivityKind::Gather);
    let cached = target("cached", "资源甲", TargetCapability::GatherNode, 1_500);
    let fresh = target("fresh", "资源乙", TargetCapability::GatherNode, 1_001);
    let enemy = target("enemy", "强盗", TargetCapability::Enemy, 1_300);
    callback(&mut runtime, 1_000, &[cached.clone()]);
    let old_navigation = runtime.pending_navigation_id.unwrap();

    // Act
    let intents = callback(&mut runtime, 2_000, &[cached, fresh, enemy]);

    // Assert: AutoGet's false return does not erase m_GetNpc before AutoAttack.
    assert!(
        matches!(
            intents.as_slice(),
            [Intent::CancelNavigation { navigation_id, .. },
             Intent::NavigateToEntity { activity: ActivityKind::Combat, target_entity_id, .. }]
                if *navigation_id == old_navigation && target_entity_id == "enemy"
        ),
        "{intents:?}"
    );
    assert_eq!(
        runtime
            .resource_resume_target
            .as_ref()
            .map(|lease| lease.entity_id.as_str()),
        Some("cached")
    );
}

fn assert_cached_resource_resumes_after_ordinary_enemy(
    kind: ActivityKind,
    capability: TargetCapability,
    attempts: u8,
) {
    // Arrange: enemy now leaves; cached A is still the same entity, while B
    // is nearer. Source keeps m_GetNpc/m_DigNpc/m_PeelNpc independently.
    let (mut runtime, cached, fresh) = ordinary_enemy_defers_cached_resource(kind, capability);
    runtime.source_attempt_count = attempts;

    // Act
    let intents = callback(&mut runtime, 3_000, &[fresh, cached]);

    // Assert
    assert!(
        matches!(
            intents.as_slice(),
            [Intent::NavigateToEntity { activity, target_entity_id, .. }]
                if *activity == kind && target_entity_id == "cached"
        ),
        "{kind:?}: {intents:?}"
    );
    assert_eq!(runtime.target.as_ref().unwrap().entity_id, "cached");
    assert_eq!(runtime.source_attempt_count, attempts);
}

#[test]
fn cached_gather_resumes_after_ordinary_enemy_vanishes() {
    assert_cached_resource_resumes_after_ordinary_enemy(
        ActivityKind::Gather,
        TargetCapability::GatherNode,
        3,
    );
}

#[test]
fn cached_mine_resumes_after_ordinary_enemy_vanishes() {
    assert_cached_resource_resumes_after_ordinary_enemy(
        ActivityKind::Mine,
        TargetCapability::MineNode,
        3,
    );
}

#[test]
fn cached_skin_resumes_after_ordinary_enemy_vanishes() {
    assert_cached_resource_resumes_after_ordinary_enemy(
        ActivityKind::Skin,
        TargetCapability::SkinnableCorpse,
        0,
    );
}

#[test]
fn resource_deferral_coordinates_living_companions_before_the_attack() {
    // Arrange: the inverse of the noncombat companion guard's closer-herb case.
    let mut runtime = ready(ActivityKind::Gather);
    let mut actor = player();
    actor.has_living_companions = true;
    let targets = [
        target("herb", "药草", TargetCapability::GatherNode, 1_020),
        target("enemy", "强盗", TargetCapability::Enemy, 1_010),
    ];
    runtime.medicine_tick(
        1_000,
        &Default::default(),
        &Default::default(),
        &Default::default(),
    );
    // Act
    let intents = runtime.main_loop_tick(1_000, &actor, &targets, &[skill("fire", 100)]);
    // Assert
    let [Intent::CoordinateCompanions { token }, Intent::UseSkill {
        target_entity_id, ..
    }] = intents.as_slice()
    else {
        panic!("{intents:?}")
    };
    assert_eq!(target_entity_id, "enemy");
    assert_eq!(token.target_entity_id, "enemy");
    assert!(runtime.accepts_companion_target(token));
}
