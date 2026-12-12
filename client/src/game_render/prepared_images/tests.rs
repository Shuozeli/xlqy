use super::PreparedImages;

#[test]
fn repeated_frame_plans_keep_the_same_pending_lease() {
    // Arrange
    let mut images = PreparedImages::<usize>::default();
    images.replace_with(["pending".into()], 1288, |_| false, |_| 17);
    let mut loads = 0;
    // Act
    let accepted = images.replace_with(
        ["pending".into()],
        1288,
        |_| false,
        |_| {
            loads += 1;
            99
        },
    );
    // Assert
    assert!(accepted);
    assert_eq!(loads, 0);
    assert_eq!(images.get("pending"), Some(&17));
}

#[test]
fn changed_equipment_releases_old_local_clip() {
    // Arrange
    let mut images = PreparedImages::<usize>::default();
    images.replace_with(["cloth1".into()], 1288, |_| false, |_| 1);
    // Act
    images.replace_with(["cloth2".into()], 1288, |_| false, |_| 2);
    // Assert
    assert!(images.get("cloth1").is_none());
    assert_eq!(images.get("cloth2"), Some(&2));
}

#[test]
fn empty_plan_releases_all_prepared_assets() {
    // Arrange
    let mut images = PreparedImages::<usize>::default();
    images.replace_with(["old".into()], 1288, |_| false, |_| 1);
    // Act
    images.replace_with([], 1288, |_| false, |_| 2);
    // Assert
    assert!(images.get("old").is_none());
}

#[test]
fn duplicate_requests_do_not_consume_extra_leases() {
    // Arrange
    let mut images = PreparedImages::<usize>::default();
    let mut loads = 0;
    // Act
    let accepted = images.replace_with(
        std::iter::repeat_n("same".into(), 600),
        1288,
        |_| false,
        |_| {
            loads += 1;
            1
        },
    );
    // Assert
    assert!(accepted);
    assert_eq!(loads, 1);
}

#[test]
fn oversize_plan_is_rejected_before_loading_any_new_asset() {
    // Arrange
    let mut images = PreparedImages::<usize>::default();
    images.replace_with(["old".into()], 1288, |_| false, |_| 1);
    let mut loads = 0;
    // Act
    let accepted = images.replace_with(
        (0..1289).map(|n| n.to_string()),
        1288,
        |_| false,
        |_| {
            loads += 1;
            2
        },
    );
    // Assert
    assert!(!accepted);
    assert_eq!(loads, 0);
    assert!(images.get("old").is_none());
}

#[test]
fn local_budget_includes_bidirectional_body_mount_sitting_and_spell_bridges() {
    // Arrange
    let mut images = PreparedImages::<usize, 128>::default();
    // Act
    let accepted = images.replace_with((0..128).map(|n| n.to_string()), 128, |_| false, |_| 1);
    // Assert
    assert!(accepted);
    assert_eq!(images.get("127"), Some(&1));
}

#[test]
fn map_pool_retains_its_own_smaller_bound() {
    // Arrange
    let mut images = PreparedImages::<usize, 512>::default();
    // Act
    let accepted = images.replace_with((0..513).map(|n| n.to_string()), 1288, |_| false, |_| 1);
    // Assert
    assert!(!accepted);
    assert!(images.get("0").is_none());
}

#[test]
fn remote_pool_still_rejects_more_than_1024_images_before_loading() {
    // Arrange
    let mut images = PreparedImages::<usize, 1024>::default();
    assert!(images.replace_with((0..1024).map(|n| n.to_string()), 1288, |_| false, |_| 1));
    let mut loads = 0;
    // Act
    let accepted = images.replace_with(
        (0..1025).map(|n| n.to_string()),
        1288,
        |_| false,
        |_| {
            loads += 1;
            2
        },
    );
    // Assert
    assert!(!accepted);
    assert_eq!(loads, 0);
    assert!(images.get("0").is_none());
}

#[test]
fn a_plan_admitted_in_full_is_complete() {
    // Arrange
    let mut images = PreparedImages::<usize>::default();
    // Act
    images.replace_with(["a".into(), "b".into(), "a".into()], 4, |_| true, |_| 1);
    // Assert
    assert!(images.complete());
}

#[test]
fn a_plan_held_back_by_the_in_flight_limit_is_not_complete() {
    // Arrange
    let mut images = PreparedImages::<usize>::default();
    // Act: one lease, two new images still loading.
    images.replace_with(["a".into(), "b".into()], 1, |_| true, |_| 1);
    // Assert: the caller must replan so "b" gets its lease later.
    assert!(!images.complete());
    assert!(images.get("b").is_none());
}

#[test]
fn an_oversize_plan_is_not_complete() {
    // Arrange
    let mut images = PreparedImages::<usize, 1>::default();
    // Act
    images.replace_with(["a".into(), "b".into()], 4, |_| false, |_| 1);
    // Assert
    assert!(!images.complete());
}

#[test]
fn settle_drops_finished_loads_from_the_in_flight_set_only() {
    // Arrange: two leases in flight, then both finish.
    let mut images = PreparedImages::<usize>::default();
    images.replace_with(["a".into(), "b".into()], 2, |_| true, |_| 1);
    // Act
    images.settle(|_| false);
    // Assert: the images stay, and their leases are free for a new plan.
    assert_eq!(images.get("a"), Some(&1));
    assert_eq!(images.len(), 2);
    images.replace_with(["a".into(), "b".into(), "c".into(), "d".into()], 2, |_| true, |_| 2);
    assert_eq!(images.get("c"), Some(&2));
    assert_eq!(images.get("d"), Some(&2));
}
