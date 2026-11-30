use super::*;

fn callback(
    runtime: &mut Runtime,
    now: u64,
    player: &PlayerObservation,
    targets: &[TargetObservation],
) -> Vec<Intent> {
    runtime.medicine_tick(
        now,
        &Default::default(),
        &Default::default(),
        &Default::default(),
    );
    runtime.main_loop_tick(now, player, targets, &[])
}

fn ready() -> Runtime {
    let mut runtime = running(config(vec![activity(ActivityKind::Pickup)]));
    callback(&mut runtime, 0, &player(), &[]);
    runtime
}

fn drop_at(id: &str, dx: u16, dy: u16) -> TargetObservation {
    let mut drop = target(id, "铁矿石", TargetCapability::PickupItem, 1000 + dx);
    drop.y += dy;
    drop
}

fn picked(intents: &[Intent]) -> Option<&str> {
    intents.iter().find_map(|intent| match intent {
        Intent::PickupItem { drop_id, .. } => Some(drop_id.as_str()),
        _ => None,
    })
}

fn mark_attempt(runtime: &mut Runtime) {
    let actions = callback(runtime, 1000, &player(), &[drop_at("old", 10, 0)]);
    assert_eq!(picked(&actions), Some("old"));
    let action_id = runtime.pending_action_id.unwrap();
    runtime.action_resolved(action_id, false, false, 1000);
}

#[test]
fn pickup_uses_truncated_weighted_distance_not_rectangle_corners() {
    for (dx, dy, expected) in [
        (200, 0, true),
        (200, 1, true),
        (200, 10, true),
        (200, 11, false),
        (200, 100, false),
        (201, 0, false),
        (0, 100, true),
        (0, 101, false),
    ] {
        // Arrange
        let mut runtime = ready();
        // Act
        let actions = callback(&mut runtime, 1000, &player(), &[drop_at("ore", dx, dy)]);
        // Assert
        assert_eq!(
            picked(&actions).is_some(),
            expected,
            "dx={dx} dy={dy}: {actions:?}"
        );
        if !expected {
            assert!(
                matches!(
                    actions.as_slice(),
                    [Intent::NavigateToEntity {
                        activity: ActivityKind::Pickup,
                        desired_distance: Some(200),
                        ..
                    }]
                ),
                "{actions:?}"
            );
        }
    }
}

#[test]
fn only_source_distance_at_most_four_hundred_can_be_pursued() {
    for (dx, dy, expected) in [
        (400, 0, true),
        (400, 14, true),
        (400, 15, false),
        (401, 0, false),
        (0, 200, true),
        (0, 201, false),
        (60000, 1000, false),
    ] {
        // Arrange
        let mut runtime = ready();
        // Act
        let actions = callback(&mut runtime, 1000, &player(), &[drop_at("ore", dx, dy)]);
        // Assert
        assert_eq!(
            actions
                .iter()
                .any(|i| matches!(i, Intent::NavigateToEntity { .. })),
            expected,
            "{dx},{dy}: {actions:?}"
        );
    }
}

#[test]
fn bag_gate_is_the_bag_capacity_like_the_source_forty_slot_bag() {
    // Assistant.cpp:1032 `GetCount() > 40` equals the original 40-slot bag
    // (Equip.cpp:154), so the gate follows Inventory::BAG_SLOTS.
    let capacity = xlqy3_shared::models::Inventory::BAG_SLOTS;
    for count in [0, 40, 41, capacity - 1, capacity, capacity + 1] {
        // Arrange
        let mut runtime = ready();
        let mut actor = player();
        actor.occupied_bag_slots = count;
        // Act
        let actions = callback(&mut runtime, 1000, &actor, &[drop_at("ore", 10, 0)]);
        // Assert
        assert_eq!(
            picked(&actions).is_some(),
            count <= capacity,
            "count={count}: {actions:?}"
        );
    }
}

#[test]
fn first_eligible_floor_entry_wins_even_when_the_second_is_closer() {
    // Arrange: GameMain::RecvMapItem appends with AddTail; AutoPickItem scans head first.
    let mut runtime = ready();
    let targets = [drop_at("first", 300, 0), drop_at("near", 10, 0)];
    // Act
    let actions = callback(&mut runtime, 1000, &player(), &targets);
    // Assert
    assert!(
        matches!(actions.as_slice(),[Intent::NavigateToEntity {target_entity_id,..}]
        if target_entity_id=="first"),
        "{actions:?}"
    );
}

#[test]
fn a_rejected_attempt_is_not_repeated_on_the_next_callback() {
    // Arrange
    let mut runtime = ready();
    mark_attempt(&mut runtime);
    // Act
    let actions = callback(&mut runtime, 2000, &player(), &[drop_at("old", 10, 0)]);
    // Assert
    assert_eq!(picked(&actions), None, "{actions:?}");
}

#[test]
fn another_item_with_the_same_display_name_can_still_be_picked() {
    // Arrange
    let mut runtime = ready();
    mark_attempt(&mut runtime);
    // Act
    let actions = callback(
        &mut runtime,
        2000,
        &player(),
        &[drop_at("old", 10, 0), drop_at("new", 20, 0)],
    );
    // Assert
    assert_eq!(picked(&actions), Some("new"), "{actions:?}");
}

#[test]
fn stop_restart_and_config_save_do_not_erase_attempted_item_ids() {
    // Arrange
    let mut runtime = ready();
    mark_attempt(&mut runtime);
    runtime.stop(StopReason::UserRequested);
    runtime
        .start_at(
            8,
            runtime.revision,
            config(vec![activity(ActivityKind::Pickup)]),
            1500,
        )
        .unwrap();
    runtime
        .update_config(config(vec![activity(ActivityKind::Pickup)]))
        .unwrap();
    // Act
    let actions = callback(&mut runtime, 2000, &player(), &[drop_at("old", 10, 0)]);
    // Assert
    assert_eq!(picked(&actions), None, "{actions:?}");
}

#[test]
fn six_hundred_wall_seconds_are_not_six_hundred_callbacks() {
    // Arrange
    let mut runtime = ready();
    mark_attempt(&mut runtime);
    // Act: a delivery stall advances the source m_Timer only once.
    let actions = callback(&mut runtime, 600000, &player(), &[drop_at("old", 10, 0)]);
    // Assert
    assert_eq!(picked(&actions), None, "{actions:?}");
}

#[test]
fn attempted_ids_clear_on_the_six_hundredth_eligible_callback() {
    // Arrange
    let mut runtime = ready();
    mark_attempt(&mut runtime);
    for second in 2..600 {
        callback(&mut runtime, second * 1000, &player(), &[]);
    }
    // Act
    let actions = callback(&mut runtime, 600000, &player(), &[drop_at("old", 10, 0)]);
    // Assert
    assert_eq!(picked(&actions), Some("old"), "{actions:?}");
}

#[test]
fn full_bag_at_modulo_boundary_does_not_clear_attempts_later() {
    // Arrange
    let mut runtime = ready();
    mark_attempt(&mut runtime);
    for second in 2..600 {
        callback(&mut runtime, second * 1000, &player(), &[]);
    }
    let mut full = player();
    full.occupied_bag_slots = xlqy3_shared::models::Inventory::BAG_SLOTS + 1;
    callback(&mut runtime, 600000, &full, &[]);
    // Act
    let actions = callback(&mut runtime, 601000, &player(), &[drop_at("old", 10, 0)]);
    // Assert
    assert_eq!(picked(&actions), None, "{actions:?}");
}

#[test]
fn lease_outside_source_radius_is_released_instead_of_chased_forever() {
    // Arrange
    let mut runtime = ready();
    callback(&mut runtime, 1000, &player(), &[drop_at("old", 300, 0)]);
    let mut moved = player();
    moved.x = 1701;
    // Act
    let actions = callback(&mut runtime, 2000, &moved, &[drop_at("old", 300, 0)]);
    // Assert
    assert!(runtime.target.is_none(), "{actions:?}");
    assert!(
        actions
            .iter()
            .any(|i| matches!(i, Intent::CancelNavigation { .. })),
        "{actions:?}"
    );
}

#[test]
fn pickup_completion_resumes_the_exact_cached_gather_node() {
    // Arrange: AutoGet caches m_GetNpc by name; AutoPickItem runs first but
    // never clears that field in the original Assistant.cpp.
    let mut runtime = running(config(vec![
        activity(ActivityKind::Pickup),
        activity(ActivityKind::Gather),
    ]));
    callback(&mut runtime, 0, &player(), &[]);
    let herb_a = target("herb-a", "旧药草", TargetCapability::GatherNode, 1_500);
    let herb_b = target("herb-b", "新药草", TargetCapability::GatherNode, 1_002);
    let first = callback(&mut runtime, 1_000, &player(), &[herb_a.clone()]);
    assert!(
        matches!(first.as_slice(), [Intent::NavigateToEntity {target_entity_id, ..}]
        if target_entity_id == "herb-a"),
        "{first:?}"
    );
    // AutoPickItem does not touch the shared m_AttackCount either.
    for _ in 0..3 {
        runtime.record_resource_attempt();
    }
    let drop = drop_at("drop", 1, 0);

    // Act: a nearer floor item interrupts the pursuit, then a new nearer
    // resource appears after that item is picked up.
    let pickup = callback(&mut runtime, 2_000, &player(), &[drop, herb_a.clone()]);
    assert_eq!(picked(&pickup), Some("drop"), "{pickup:?}");
    let pickup_action_id = runtime.pending_action_id.expect("pickup action");
    runtime.action_resolved(pickup_action_id, true, true, 2_000);
    let resumed = callback(&mut runtime, 3_000, &player(), &[herb_a, herb_b]);

    // Assert: source FindName(m_GetNpc) must resume A, not select nearer B.
    assert_eq!(runtime.source_attempt_count, 3);
    assert!(
        matches!(resumed.as_slice(), [Intent::NavigateToEntity {target_entity_id, activity: ActivityKind::Gather, ..}]
        if target_entity_id == "herb-a"),
        "{resumed:?}"
    );
}

#[test]
fn changing_floor_items_does_not_overwrite_the_cached_gather_node() {
    // Arrange: original AutoPickItem rescans floor items each callback while
    // AutoGet keeps m_GetNpc across both attempted items.
    let mut runtime = running(config(vec![
        activity(ActivityKind::Pickup),
        activity(ActivityKind::Gather),
    ]));
    callback(&mut runtime, 0, &player(), &[]);
    let herb_a = target("herb-a", "旧药草", TargetCapability::GatherNode, 1_500);
    let herb_b = target("herb-b", "新药草", TargetCapability::GatherNode, 1_002);
    callback(&mut runtime, 1_000, &player(), &[herb_a.clone()]);
    let first_drop = drop_at("drop-1", 1, 0);
    let first = callback(
        &mut runtime,
        2_000,
        &player(),
        &[first_drop.clone(), herb_a.clone()],
    );
    assert_eq!(picked(&first), Some("drop-1"));
    let first_action_id = runtime.pending_action_id.expect("first pickup action");
    runtime.action_resolved(first_action_id, false, false, 2_000);

    // Act: the rejected item remains visible, but the next eligible floor
    // item replaces it and completes before the old herb returns to focus.
    let second_drop = drop_at("drop-2", 2, 0);
    let second = callback(
        &mut runtime,
        3_000,
        &player(),
        &[first_drop, second_drop, herb_a.clone()],
    );
    assert_eq!(picked(&second), Some("drop-2"), "{second:?}");
    let second_action_id = runtime.pending_action_id.expect("second pickup action");
    runtime.action_resolved(second_action_id, true, true, 3_000);
    let resumed = callback(&mut runtime, 4_000, &player(), &[herb_a, herb_b]);

    // Assert: two pickup leases must not replace source m_GetNpc with B.
    assert!(
        matches!(resumed.as_slice(), [Intent::NavigateToEntity {target_entity_id, activity: ActivityKind::Gather, ..}]
        if target_entity_id == "herb-a"),
        "{resumed:?}"
    );
}
