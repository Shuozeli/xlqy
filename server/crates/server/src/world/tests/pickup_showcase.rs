#![cfg(test)]

use super::*;

fn fixture() -> World {
    let mut world = validation_world();
    world.debug_simulation = true;
    world.data_mut().items =
        ItemCatalogue::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")).unwrap();
    world
        .maps
        .insert("测试地图".into(), MapInstance::new("测试地图".into()));
    connected_chat_player(&mut world, "ArtPick", "测试地图", 1000, 500);
    world
}

fn pursuing_gather() -> crate::assistant::Runtime {
    let mut runtime = crate::assistant::Runtime::default();
    runtime.run_id = 7;
    runtime.phase = crate::assistant::Phase::Pursuing;
    runtime.target = Some(crate::assistant::TargetLease {
        entity_id: "herb-a".into(),
        activity: crate::assistant::ActivityKind::Gather,
        acquired_at_ms: 1_000,
        last_observed_at_ms: 1_000,
    });
    runtime
}

#[test]
fn late_pickup_showcase_inserts_real_floor_items_without_mutating_assistant_or_inventory() {
    // Arrange: the assistant has already cached the resource before the
    // debug-only fixture inserts a later floor item.
    let mut world = fixture();
    world
        .assistant_runtimes
        .insert("ArtPick".into(), pursuing_gather());
    let before_inventory = serde_json::to_value(&world.online["ArtPick"].inventory).unwrap();
    let before_npcs = world.maps["测试地图"].npcs.len();
    let mut events = world.maps["测试地图"].observe();

    // Act
    world
        .arrange_debug_pickup_late("ArtPick", 7, false)
        .unwrap();

    // Assert: only source FloorItem additions are published. The regular
    // gameplay command must still perform any eventual pickup and reward.
    let runtime = &world.assistant_runtimes["ArtPick"];
    assert_eq!(runtime.run_id, 7);
    assert_eq!(runtime.phase, crate::assistant::Phase::Pursuing);
    assert_eq!(runtime.target.as_ref().unwrap().entity_id, "herb-a");
    assert_eq!(world.maps["测试地图"].npcs.len(), before_npcs);
    assert_eq!(
        serde_json::to_value(&world.online["ArtPick"].inventory).unwrap(),
        before_inventory
    );
    let items = &world.maps["测试地图"].floor_items;
    assert_eq!(items.len(), 2);
    assert_eq!(
        (&items[0].item.name[..], items[0].item.quantity),
        ("铁矿石", 2)
    );
    assert_eq!(
        (&items[1].item.name[..], items[1].item.quantity),
        ("孔雀石", 3)
    );
    for item in items {
        assert_eq!(item.owner, "ArtPick");
        world.data.items.validate_slot(&item.item).unwrap();
        assert!(matches!(
            events.try_recv().unwrap(),
            S2cMsg::FloorItem { appeared: true, .. }
        ));
    }
}

#[test]
fn late_corner_pickup_showcase_keeps_the_cached_resource_and_requires_walking() {
    // Arrange
    let mut world = fixture();
    world
        .assistant_runtimes
        .insert("ArtPick".into(), pursuing_gather());
    let before = world.online["ArtPick"].clone();

    // Act
    world.arrange_debug_pickup_late("ArtPick", 8, true).unwrap();

    // Assert
    let runtime = &world.assistant_runtimes["ArtPick"];
    assert_eq!(runtime.run_id, 7);
    assert_eq!(runtime.phase, crate::assistant::Phase::Pursuing);
    assert_eq!(runtime.target.as_ref().unwrap().entity_id, "herb-a");
    let first = &world.maps["测试地图"].floor_items[0];
    assert_eq!(before.location.x.abs_diff(first.x), 200);
    assert_eq!(before.location.y.abs_diff(first.y), 100);
    assert!(world
        .data
        .passability
        .find_source_path(
            &before.location.map,
            before.location.x,
            before.location.y,
            first.x,
            first.y,
            before.is_mounted(),
        )
        .is_some());
    assert_eq!(
        serde_json::to_value(&world.online["ArtPick"].inventory).unwrap(),
        serde_json::to_value(&before.inventory).unwrap()
    );
}

#[test]
fn late_pickup_showcase_fails_closed_without_an_active_cached_resource() {
    for invalid in [
        "no-runtime",
        "idle",
        "no-target",
        "combat",
        "suspended",
        "production",
        "wrong-owner",
        "batch-zero",
    ] {
        // Arrange
        let mut world = fixture();
        let mut runtime = pursuing_gather();
        match invalid {
            "no-runtime" => {}
            "idle" => runtime.phase = crate::assistant::Phase::Idle,
            "no-target" => runtime.target = None,
            "combat" => {
                runtime.target.as_mut().unwrap().activity = crate::assistant::ActivityKind::Combat
            }
            "suspended" => runtime.phase = crate::assistant::Phase::Suspended,
            "production" => world.debug_simulation = false,
            _ => {}
        }
        if invalid != "no-runtime" {
            world.assistant_runtimes.insert("ArtPick".into(), runtime);
        }
        let player = if invalid == "wrong-owner" {
            "Other"
        } else {
            "ArtPick"
        };
        let batch = if invalid == "batch-zero" { 0 } else { 9 };
        let before_inventory = serde_json::to_value(&world.online["ArtPick"].inventory).unwrap();

        // Act
        let result = world.arrange_debug_pickup_late(player, batch, false);

        // Assert
        assert!(result.is_err(), "{invalid}");
        assert!(world.maps["测试地图"].floor_items.is_empty(), "{invalid}");
        assert_eq!(
            serde_json::to_value(&world.online["ArtPick"].inventory).unwrap(),
            before_inventory,
            "{invalid}"
        );
    }
}

#[test]
fn corner_fixture_requires_walking_without_awarding_inventory() {
    // Arrange
    let mut world = fixture();
    let before = world.online["ArtPick"].clone();
    // Act
    world
        .arrange_debug_pickup_layout("ArtPick", 3, true)
        .unwrap();
    // Assert
    let item = &world.maps["测试地图"].floor_items[0];
    assert_eq!(item.item.name, "铁矿石");
    assert_eq!(before.location.x.abs_diff(item.x), 200);
    assert_eq!(before.location.y.abs_diff(item.y), 100);
    assert!(world
        .data
        .passability
        .find_source_path(
            &before.location.map,
            before.location.x,
            before.location.y,
            item.x,
            item.y,
            before.is_mounted(),
        )
        .is_some());
    assert_eq!(
        serde_json::to_value(&world.online["ArtPick"].inventory).unwrap(),
        serde_json::to_value(&before.inventory).unwrap()
    );
    assert_eq!(
        (
            world.online["ArtPick"].location.x,
            world.online["ArtPick"].location.y
        ),
        (before.location.x, before.location.y)
    );
}

#[test]
fn pickup_showcase_arranges_source_items_without_awarding_inventory() {
    // Arrange
    let mut world = fixture();
    let before = world.online["ArtPick"].clone();
    let mut events = world.maps["测试地图"].observe();
    // Act
    world.arrange_debug_pickup("ArtPick", 1).unwrap();
    // Assert
    let items = &world.maps["测试地图"].floor_items;
    assert_eq!(items.len(), 2);
    for (index, (name, quantity)) in [("铁矿石", 2), ("孔雀石", 3)].into_iter().enumerate() {
        let item = &items[index];
        assert_eq!((&item.item.name[..], item.item.quantity), (name, quantity));
        world.data.items.validate_slot(&item.item).unwrap();
        assert_eq!(item.owner, "ArtPick");
        assert_eq!((item.protect_ticks, item.life_ticks), (30, 90));
        assert!(world
            .data
            .passability
            .is_passable("测试地图", item.x, item.y, false));
        assert!(matches!(
            events.try_recv().unwrap(),
            S2cMsg::FloorItem { appeared: true, .. }
        ));
    }
    assert_eq!(
        serde_json::to_value(&world.online["ArtPick"].inventory).unwrap(),
        serde_json::to_value(&before.inventory).unwrap()
    );
}

#[test]
fn replacement_removes_only_this_owned_fixture_and_retains_other_drops() {
    // Arrange
    let mut world = fixture();
    world.arrange_debug_pickup("ArtPick", 1).unwrap();
    let other = world.data.items.new_slot("铁矿石", 1).unwrap();
    world
        .maps
        .get_mut("测试地图")
        .unwrap()
        .drop_item(other, 1100, 550, "Other".into());
    let other_id = "debug-pickup/ArtPick/1/other-owner".to_string();
    world
        .maps
        .get_mut("测试地图")
        .unwrap()
        .floor_items
        .last_mut()
        .unwrap()
        .id = other_id.clone();
    let mut events = world.maps["测试地图"].observe();
    // Act
    world.arrange_debug_pickup("ArtPick", 2).unwrap();
    // Assert
    let items = &world.maps["测试地图"].floor_items;
    assert_eq!(items.len(), 3);
    assert!(items
        .iter()
        .any(|item| item.id == other_id && item.owner == "Other"));
    assert_eq!(
        items
            .iter()
            .filter(|item| item.id.starts_with("debug-pickup/ArtPick/2/"))
            .count(),
        2
    );
    for appeared in [false, false, true, true] {
        assert!(
            matches!(events.try_recv().unwrap(), S2cMsg::FloorItem { appeared: actual, .. } if actual == appeared)
        );
    }
}

#[test]
fn replacement_removes_expired_protection_fixture_but_not_unrelated_public_drops() {
    // Arrange: source lifecycle clears ownership before the floor item expires.
    let mut world = fixture();
    world.arrange_debug_pickup("ArtPick", 1).unwrap();
    let other = world.data.items.new_slot("铁矿石", 1).unwrap();
    let map = world.maps.get_mut("测试地图").unwrap();
    map.drop_item(other, 1100, 550, "Other".into());
    let other_id = map.floor_items.last().unwrap().id.clone();
    map.process_source_floor_lifecycle(30);
    assert!(map.floor_items.iter().all(|item| item.owner.is_empty()));
    let mut events = map.observe();
    // Act
    world.arrange_debug_pickup("ArtPick", 2).unwrap();
    // Assert
    let items = &world.maps["测试地图"].floor_items;
    assert_eq!(items.len(), 3);
    assert!(items.iter().any(|item| item.id == other_id));
    assert!(!items
        .iter()
        .any(|item| item.id.starts_with("debug-pickup/ArtPick/1/")));
    for appeared in [false, false, true, true] {
        assert!(matches!(events.try_recv().unwrap(),
            S2cMsg::FloorItem { appeared: actual, .. } if actual == appeared));
    }
}

#[test]
fn invalid_or_live_production_requests_leave_existing_drops_intact() {
    for failure in [
        "production",
        "offline",
        "dead",
        "running",
        "blocked",
        "missing-map",
        "batch",
    ] {
        // Arrange
        let mut world = fixture();
        world.arrange_debug_pickup("ArtPick", 1).unwrap();
        let before: Vec<_> = world.maps["测试地图"]
            .floor_items
            .iter()
            .map(|item| item.id.clone())
            .collect();
        match failure {
            "production" => world.debug_simulation = false,
            "offline" => {
                world.online.remove("ArtPick");
            }
            "dead" => world.online.get_mut("ArtPick").unwrap().actor.dead = true,
            "running" => {
                let mut runtime = crate::assistant::Runtime::default();
                runtime.phase = crate::assistant::Phase::Searching;
                world.assistant_runtimes.insert("ArtPick".into(), runtime);
            }
            "blocked" => world.data_mut().passability.insert_test_map(
                "测试地图",
                64,
                64,
                vec![crate::passability::MAP_OBST; 64 * 64],
            ),
            "missing-map" => {
                world.online.get_mut("ArtPick").unwrap().location.map = "不存在".into()
            }
            _ => {}
        }
        // Act
        let result = world.arrange_debug_pickup("ArtPick", if failure == "batch" { 0 } else { 2 });
        // Assert
        assert!(result.is_err(), "{failure}");
        assert_eq!(
            world.maps["测试地图"]
                .floor_items
                .iter()
                .map(|item| item.id.clone())
                .collect::<Vec<_>>(),
            before
        );
    }
}

#[test]
fn equipment_pickup_showcase_drops_one_owned_decomposable_weapon() {
    // Arrange
    let mut world = fixture();
    let before = world.online["ArtPick"].clone();

    // Act
    world.arrange_debug_equipment_pickup("ArtPick", 1).unwrap();

    // Assert
    let items = &world.maps["测试地图"].floor_items;
    assert_eq!(items.len(), 1);
    let item = &items[0];
    assert_eq!((&item.item.name[..], item.item.quantity), ("金鳞刀", 1));
    assert_eq!(item.item.item_class, 0, "a 凡器");
    world.data.items.validate_slot(&item.item).unwrap();
    assert_eq!(item.owner, "ArtPick");
    assert!(world
        .data
        .passability
        .is_passable("测试地图", item.x, item.y, false));
    assert_eq!(
        serde_json::to_value(&world.online["ArtPick"].inventory).unwrap(),
        serde_json::to_value(&before.inventory).unwrap()
    );
}
