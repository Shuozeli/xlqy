use super::PreparedImages;
use std::collections::HashSet;

fn plan(count: usize) -> impl Iterator<Item = String> {
    (0..count).map(|n| format!("frame-{n}"))
}

#[test]
fn cold_large_plan_admits_only_sixteen_in_source_order() {
    // Arrange
    let mut images = PreparedImages::<String, 1024>::default();
    let mut requests = Vec::new();
    // Act
    let accepted = images.replace_with(
        plan(640),
        16,
        |_| true,
        |url| {
            requests.push(url.to_owned());
            url.to_owned()
        },
    );
    // Assert
    assert!(accepted);
    assert_eq!(requests, plan(16).collect::<Vec<_>>());
    assert!(images.get("frame-15").is_some());
    assert!(images.get("frame-16").is_none());
}

#[test]
fn serialized_atlas_plan_admits_the_next_source_only_after_the_first_finishes() {
    // Arrange
    let mut images = PreparedImages::<String, 64>::default();
    let mut requests = Vec::new();
    images.replace_with(
        plan(3),
        1,
        |_| true,
        |url| {
            requests.push(url.to_owned());
            url.to_owned()
        },
    );

    // Act: report the first request complete and advance the unchanged plan.
    images.replace_with(
        plan(3),
        1,
        |_| false,
        |url| {
            requests.push(url.to_owned());
            url.to_owned()
        },
    );

    // Assert
    assert_eq!(requests, ["frame-0", "frame-1"]);
    assert!(images.get("frame-0").is_some());
    assert!(images.get("frame-1").is_some());
    assert!(images.get("frame-2").is_none());
}

#[test]
fn unchanged_pending_requests_are_not_reissued() {
    // Arrange
    let mut images = PreparedImages::<String>::default();
    images.replace_with(plan(640), 16, |_| true, str::to_owned);
    // Act
    images.replace_with(plan(640), 16, |_| true, |_| panic!("duplicate request"));
    // Assert
    assert_eq!(images.get("frame-0").map(String::as_str), Some("frame-0"));
    assert!(images.get("frame-16").is_none());
}

#[test]
fn success_and_failure_both_release_capacity_without_retrying_failed_image() {
    // Arrange: the fake outcome retains failure separately from readiness.
    let mut images = PreparedImages::<String>::default();
    images.replace_with(plan(640), 16, |_| true, str::to_owned);
    let ready = "frame-0";
    let failed = "frame-1";
    let mut requests = Vec::new();
    // Act
    images.replace_with(
        plan(640),
        16,
        |url| url != ready && url != failed,
        |url| {
            requests.push(url.to_owned());
            url.to_owned()
        },
    );
    // Assert
    assert_eq!(requests, ["frame-16", "frame-17"]);
    assert_eq!(images.get(failed).map(String::as_str), Some(failed));
    assert!(images.get("frame-18").is_none());
}

#[test]
fn completing_batches_eventually_admits_the_entire_plan_once() {
    // Arrange
    let mut images = PreparedImages::<String>::default();
    let mut requests = Vec::new();
    // Act: one simulated frame per completed batch, no clock or network.
    for _ in 0..41 {
        let previous = requests.len();
        images.replace_with(
            plan(640),
            16,
            |_| false,
            |url| {
                requests.push(url.to_owned());
                url.to_owned()
            },
        );
        assert!(requests.len() - previous <= 16);
    }
    // Assert
    assert_eq!(requests, plan(640).collect::<Vec<_>>());
    assert!(plan(640).all(|url| images.get(&url).is_some()));
}

#[test]
fn replacing_plans_does_not_evade_in_flight_capacity() {
    // Arrange
    let mut images = PreparedImages::<String>::default();
    images.replace_with(plan(640), 16, |_| true, str::to_owned);
    // Act
    images.replace_with(
        ["new-equipment".into()],
        16,
        |_| true,
        |_| panic!("over budget"),
    );
    // Assert
    assert!(images.get("frame-0").is_none());
    assert!(images.get("new-equipment").is_none());
}

#[test]
fn removed_pending_requests_release_capacity_when_they_finish() {
    // Arrange
    let mut images = PreparedImages::<String>::default();
    images.replace_with(plan(16), 16, |_| true, str::to_owned);
    images.replace_with([], 16, |_| true, |_| unreachable!());
    // Act
    images.replace_with(["new-equipment".into()], 16, |_| false, str::to_owned);
    // Assert
    assert!(images.get("frame-0").is_none());
    assert!(images.get("new-equipment").is_some());
}

#[test]
fn returning_plan_reuses_pending_lease_without_another_request() {
    // Arrange
    let mut images = PreparedImages::<usize>::default();
    images.replace_with(["old".into()], 1, |_| true, |_| 42);
    images.replace_with([], 1, |_| true, |_| unreachable!());
    // Act
    images.replace_with(["old".into()], 1, |_| true, |_| panic!("duplicate request"));
    // Assert
    assert_eq!(images.get("old"), Some(&42));
}

#[test]
fn rejected_plan_does_not_forget_pending_budget() {
    // Arrange
    let mut images = PreparedImages::<String, 16>::default();
    images.replace_with(plan(16), 16, |_| true, str::to_owned);
    assert!(!images.replace_with(plan(17), 16, |_| true, |_| panic!("invalid plan")));
    assert!(images.get("frame-0").is_none());
    // Act
    images.replace_with(["new".into()], 16, |_| true, |_| panic!("over budget"));
    // Assert
    assert!(images.get("new").is_none());
}

#[test]
fn zero_admission_budget_keeps_existing_but_starts_nothing() {
    // Arrange
    let mut images = PreparedImages::<String>::default();
    images.replace_with(plan(1), 1, |_| true, str::to_owned);
    // Act
    images.replace_with(plan(2), 0, |_| false, |_| panic!("zero budget"));
    // Assert
    assert!(images.get("frame-0").is_some());
    assert!(images.get("frame-1").is_none());
}

#[test]
fn duplicates_do_not_use_pending_slots() {
    // Arrange
    let mut images = PreparedImages::<String>::default();
    let mut requests = HashSet::new();
    // Act
    images.replace_with(
        plan(16).flat_map(|url| [url.clone(), url]),
        16,
        |_| true,
        |url| {
            assert!(requests.insert(url.to_owned()));
            url.to_owned()
        },
    );
    // Assert
    assert_eq!(requests.len(), 16);
    assert!(images.get("frame-15").is_some());
}
