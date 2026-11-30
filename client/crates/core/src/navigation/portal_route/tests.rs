use super::{PortalGraph, PortalLink};

fn link(from: &str, to: &str, gated: bool) -> PortalLink {
    PortalLink {
        from_map: from.into(),
        point: (100.0, 200.0),
        to_map: to.into(),
        gated,
    }
}

fn graph() -> PortalGraph {
    PortalGraph::new(vec![
        link("杭州城", "天目山", false),
        link("天目山", "杭州城", false),
        link("天目山", "黄山", false),
        link("杭州城", "仙霞岭", false),
        link("仙霞岭", "黄山", true),
        link("黄山", "天目山", false),
    ])
}

#[test]
fn plan_returns_fewest_unconditional_hops() {
    // Arrange
    let graph = graph();

    // Act
    let route = graph.plan("杭州城", "黄山").expect("route");

    // Assert
    let maps: Vec<&str> = route.iter().map(|hop| hop.to_map.as_str()).collect();
    assert_eq!(maps, ["天目山", "黄山"]);
    assert_eq!(route[0].from_map, "杭州城");
}

#[test]
fn plan_on_the_same_map_is_empty() {
    // Arrange
    let graph = graph();

    // Act
    let route = graph.plan("黄山", "黄山");

    // Assert
    assert_eq!(route, Some(Vec::new()));
}

#[test]
fn plan_never_uses_gated_portals() {
    // Arrange
    let graph = PortalGraph::new(vec![link("仙霞岭", "黄山", true)]);

    // Act
    let route = graph.plan("仙霞岭", "黄山");

    // Assert
    assert_eq!(route, None);
}

#[test]
fn plan_to_an_unknown_map_is_none() {
    // Arrange
    let graph = graph();

    // Act
    let route = graph.plan("杭州城", "不存在");

    // Assert
    assert_eq!(route, None);
}

#[test]
fn portals_on_lists_exits_in_table_order() {
    // Arrange
    let graph = graph();

    // Act
    let exits: Vec<&str> = graph
        .portals_on("杭州城")
        .map(|link| link.to_map.as_str())
        .collect();

    // Assert
    assert_eq!(exits, ["天目山", "仙霞岭"]);
}

#[test]
fn maps_are_sorted_and_unique() {
    // Arrange
    let graph = graph();

    // Act
    let maps = graph.maps();

    // Assert
    assert_eq!(maps.len(), 4);
    assert!(maps.windows(2).all(|pair| pair[0] < pair[1]));
}
