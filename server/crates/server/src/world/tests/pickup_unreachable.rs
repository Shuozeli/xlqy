#![cfg(test)]

use super::*;

fn fixture() -> World {
    let mut world = validation_world();
    world.debug_simulation = true;
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    world.data_mut().items = ItemCatalogue::load(&data).unwrap();
    world.data_mut().passability = PassabilityMap::load(&data);
    world
        .maps
        .insert("杭州城".into(), MapInstance::new("杭州城".into()));
    connected_chat_player(&mut world, "ArtPickA", "杭州城", 18_528, 10_000);
    connected_chat_player(&mut world, "ArtPickB", "杭州城", 18_336, 10_064);
    world.simulation_clock = engine_clock::controlled_clock_at(1_000_000);
    world.simulation_clock.pause().unwrap();
    world
}

#[test]
fn source_hangzhou_fixture_rejects_a_real_planner_and_only_introduces_one_public_drop() {
    // Arrange: generated source obstacles are never patched by this fixture.
    let mut world = fixture();
    let before = serde_json::to_value(&world.online).unwrap();
    let before_time = world.simulation_clock.unix_time_ms();
    let mut events = world.maps["杭州城"].observe();

    // Act
    world
        .arrange_debug_unreachable_pickup("ArtPickA", "ArtPickB", 1)
        .unwrap();

    // Assert: no movement, inventory/stat/time changes or fabricated rejection.
    assert_eq!(serde_json::to_value(&world.online).unwrap(), before);
    assert_eq!(world.simulation_clock.unix_time_ms(), before_time);
    let map = &world.maps["杭州城"];
    assert_eq!(map.floor_items.len(), 1);
    let item = &map.floor_items[0];
    assert_eq!((&item.item.name[..], item.item.quantity), ("铁矿石", 2));
    assert_eq!(item.life_ticks, 600);
    assert!(item.owner.is_empty());
    assert_eq!((item.x, item.y), (18_336, 10_064));
    assert!(world
        .data
        .passability
        .is_passable("杭州城", item.x, item.y, false));
    let intent = crate::assistant::Intent::NavigateToEntity {
        run_id: 1,
        revision: 1,
        navigation_id: 1,
        activity: crate::assistant::ActivityKind::Pickup,
        target_entity_id: item.id.clone(),
        desired_range_x: 200,
        desired_range_y: 100,
        desired_distance: Some(200),
    };
    for (x, y) in [(18_528, 10_000), (18_464, 9_968)] {
        let player = PlayerState {
            location: xlqy3_shared::models::PlayerLocation {
                x: x,
                y: y,
                ..world.online["ArtPickA"].clone().location
            },
            ..world.online["ArtPickA"].clone()
        };
        assert!(world.data.passability.is_passable("杭州城", x, y, false));
        let planned = crate::assistant::plan_navigation(&player, &world, &intent, 1, before_time);
        assert_eq!(planned.unwrap_err(), "navigation-unreachable", "at {x},{y}");
    }
    assert!(world
        .data
        .passability
        .find_source_path("杭州城", 18_528, 10_000, 18_464, 9_968, false)
        .is_some());
    assert!(matches!(
        events.try_recv().unwrap(),
        S2cMsg::FloorItem { appeared: true, .. }
    ));
    assert!(events.try_recv().is_err());
}

#[test]
fn invalid_unreachable_setup_leaves_previous_drops_intact() {
    for failure in [
        "production",
        "offline",
        "no-connection",
        "dead",
        "running",
        "different-map",
        "near",
        "reachable",
        "batch",
    ] {
        // Arrange
        let mut world = fixture();
        world
            .arrange_debug_unreachable_pickup("ArtPickA", "ArtPickB", 1)
            .unwrap();
        match failure {
            "production" => world.debug_simulation = false,
            "offline" => {
                world.online.remove("ArtPickB");
            }
            "no-connection" => {
                world.mailboxes.messages.close("ArtPickB");
            }
            "dead" => world.online.get_mut("ArtPickB").unwrap().actor.dead = true,
            "running" => {
                world
                    .online
                    .get_mut("ArtPickB")
                    .unwrap()
                    .motion
                    .move_running = true
            }
            "different-map" => {
                world.online.get_mut("ArtPickB").unwrap().location.map = "测试地图".into()
            }
            "near" => {
                let peer = world.online.get_mut("ArtPickB").unwrap();
                (peer.location.x, peer.location.y) = (18_464, 9_968);
            }
            "reachable" => {
                world
                    .data_mut()
                    .passability
                    .insert_test_map("杭州城", 440, 600, vec![0; 440 * 600])
            }
            _ => {}
        }
        let before = serde_json::to_value(world.maps["杭州城"].floor_item_views()).unwrap();
        let mut events = world.maps["杭州城"].observe();

        // Act
        let result = world.arrange_debug_unreachable_pickup(
            "ArtPickA",
            "ArtPickB",
            if failure == "batch" { 0 } else { 2 },
        );

        // Assert
        assert!(result.is_err(), "{failure}");
        assert_eq!(
            serde_json::to_value(world.maps["杭州城"].floor_item_views()).unwrap(),
            before,
            "{failure}"
        );
        assert!(events.try_recv().is_err(), "{failure}");
    }
}

#[test]
fn source_hangzhou_unreachable_pickup_allows_a_real_nearby_refresh_excursion() {
    // Arrange: two disconnected source components; A's component is large
    // enough for an ordinary walk to cross the strict nearby-list threshold.
    let mut world = fixture();
    let origin = (12_256, 10_608);
    let excursion = (11_680, 10_640);
    let drop_position = (12_512, 10_608);
    let actor = world.online.get_mut("ArtPickA").unwrap();
    (actor.location.x, actor.location.y) = origin;
    let peer = world.online.get_mut("ArtPickB").unwrap();
    (peer.location.x, peer.location.y) = drop_position;
    world
        .arrange_debug_unreachable_pickup("ArtPickA", "ArtPickB", 1)
        .unwrap();
    let target_id = world.maps["杭州城"].floor_items[0].id.clone();
    let intent = crate::assistant::Intent::NavigateToEntity {
        run_id: 1,
        revision: 1,
        navigation_id: 1,
        activity: crate::assistant::ActivityKind::Pickup,
        target_entity_id: target_id,
        desired_range_x: 200,
        desired_range_y: 100,
        desired_distance: Some(200),
    };

    // Act: the actual pickup planner and the two normal source walk routes.
    let rejected = crate::assistant::plan_navigation(
        &world.online["ArtPickA"],
        &world,
        &intent,
        1,
        world.simulation_clock.unix_time_ms(),
    );
    let outbound = world.data.passability.find_source_path(
        "杭州城",
        origin.0,
        origin.1,
        excursion.0,
        excursion.1,
        false,
    );
    let inbound = world.data.passability.find_source_path(
        "杭州城",
        excursion.0,
        excursion.1,
        origin.0,
        origin.1,
        false,
    );

    // Assert: neither route may merely end at a partial-path fallback.
    assert_eq!(rejected.unwrap_err(), "navigation-unreachable");
    assert_eq!(outbound.unwrap().waypoints.last(), Some(&excursion));
    assert_eq!(inbound.unwrap().waypoints.last(), Some(&origin));
    let mut visibility = SessionVisibility::new("ArtPickA", "杭州城", origin.0, origin.1, &[]);
    assert!(visibility.needs_refresh("杭州城", excursion.0, excursion.1));
    visibility.replace_with_items(
        "杭州城",
        crate::world::ClientView::player_centred(excursion.0, excursion.1),
        &[],
        &[],
    );
    assert!(visibility.needs_refresh("杭州城", origin.0, origin.1));
}
