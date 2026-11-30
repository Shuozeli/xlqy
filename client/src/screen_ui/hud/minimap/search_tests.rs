use bevy::prelude::Vec2;

use super::search::{MinimapSearch, RouteOwnership};

const TARGET: Vec2 = Vec2::new(3_200.0, 1_600.0);

fn route(map: &str, route: Option<Vec2>, pending: Option<Vec2>) -> RouteOwnership<'_> {
    RouteOwnership {
        map,
        route_destination: route,
        pending_destination: pending,
    }
}

fn started() -> MinimapSearch {
    let mut search = MinimapSearch::default();
    search.begin(TARGET, "长安");
    search
}

#[test]
fn search_point_is_visible_while_the_walker_runs_toward_it() {
    // Arrange
    let search = started();

    // Act
    let visible = search.visible(route("长安", Some(TARGET), None));

    // Assert
    assert_eq!(visible, Some(TARGET));
}

#[test]
fn search_point_is_visible_while_its_destination_waits_for_the_next_waypoint() {
    // Arrange
    let search = started();
    let older = Some(Vec2::new(64.0, 32.0));

    // Act
    let visible = search.visible(route("长安", older, Some(TARGET)));

    // Assert
    assert_eq!(visible, Some(TARGET));
}

#[test]
fn search_point_hides_when_another_click_replaces_the_route() {
    // Arrange
    let search = started();

    // Act
    let visible = search.visible(route("长安", Some(Vec2::new(64.0, 32.0)), None));

    // Assert
    assert_eq!(visible, None);
}

#[test]
fn search_point_hides_on_a_different_map() {
    // Arrange
    let search = started();

    // Act
    let visible = search.visible(route("洛阳", Some(TARGET), None));

    // Assert
    assert_eq!(visible, None);
}

#[test]
fn an_ended_auto_move_does_not_reappear_for_a_later_route_to_the_same_point() {
    // Arrange
    let mut search = started();
    search.settle(route("长安", None, None));

    // Act
    let visible = search.visible(route("长安", Some(TARGET), None));

    // Assert
    assert_eq!(visible, None);
}

#[test]
fn settle_keeps_a_search_point_whose_auto_move_is_still_running() {
    // Arrange
    let mut search = started();
    search.settle(route("长安", Some(TARGET), None));

    // Act
    let visible = search.visible(route("长安", Some(TARGET), None));

    // Assert
    assert_eq!(visible, Some(TARGET));
}
