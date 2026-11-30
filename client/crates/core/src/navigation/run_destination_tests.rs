use super::source_run_destination;

#[test]
fn initial_run_sends_raw_requested_destination_instead_of_first_waypoint() {
    // Arrange: the source path returned an effective point on a blocked route.
    let requested = Some((9734.0, 18406.0));
    let first_waypoint = (8160.0, 15536.0);

    // Act
    let destination = source_run_destination(requested, first_waypoint);

    // Assert
    assert_eq!(destination, (9734.0, 18406.0));
}

#[test]
fn initial_run_without_requested_destination_keeps_waypoint_fallback() {
    // Arrange: a route-less local step has no separate requested endpoint.
    let first_waypoint = (8160.0, 15536.0);

    // Act
    let destination = source_run_destination(None, first_waypoint);

    // Assert
    assert_eq!(destination, first_waypoint);
}
