use super::*;
use crate::{
    passability::PassabilityMap,
    world::{MapInstance, World},
};
use xlqy3_shared::models::{ItemSlot, PlayerState};

fn fixture() -> (World, PlayerState, NavigationExecution) {
    let mut passability = PassabilityMap::new();
    passability.insert_test_map("test", 64, 64, vec![0; 4096]);
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        passability,
        crate::mounts::MountCatalogue::default(),
    );
    let mut map = MapInstance::new("test".into());
    map.drop_item(
        ItemSlot {
            name: "铁矿石".into(),
            quantity: 2,
            ..Default::default()
        },
        400,
        300,
        "ArtPick".into(),
    );
    let drop_id = map.floor_items[0].id.clone();
    world.maps.insert("test".into(), map);
    let player = PlayerState {
        name: "ArtPick".into(),
        location: xlqy3_shared::models::PlayerLocation { map: "test".into(), x: 200, y: 200, ..Default::default() },
        derived: xlqy3_shared::models::DerivedStats { speed: 3, life_max: 100, ..Default::default() },
        pools: xlqy3_shared::models::PlayerPools { life: 100, ..Default::default() },
        ..Default::default()
    };
    let intent = Intent::NavigateToEntity {
        run_id: 1,
        revision: 1,
        navigation_id: 1,
        activity: ActivityKind::Pickup,
        target_entity_id: drop_id,
        desired_range_x: 200,
        desired_range_y: 100,
        desired_distance: Some(200),
    };
    let (execution, _) = plan_navigation(&player, &world, &intent, 1, 0).unwrap();
    (world, player, execution)
}

#[test]
fn a_live_floor_item_does_not_become_target_lost_during_navigation() {
    // Arrange: dx200/dy100 is inside the old rectangle but outside source distance200.
    let (world, mut player, mut execution) = fixture();
    // Act
    let result = advance_navigation(&mut execution, &mut player, &world, 40);
    // Assert
    assert_eq!(result, NavigationAdvance::Progress);
    assert_ne!((player.location.x, player.location.y), (200, 200));
}

#[test]
fn floor_pursuit_reaches_the_weighted_pickup_range_before_stopping() {
    // Arrange
    let (world, mut player, mut execution) = fixture();
    let mut result = NavigationAdvance::Progress;
    // Act
    for now in (40..=4000).step_by(40) {
        result = advance_navigation(&mut execution, &mut player, &world, now);
        if result != NavigationAdvance::Progress {
            break;
        }
    }
    // Assert
    assert_eq!(result, NavigationAdvance::Reached);
    assert_ne!((player.location.x, player.location.y), (200, 200));
    assert!(source_distance_in_range(player.location.x, player.location.y, 400, 300, 200));
}

#[test]
fn expired_floor_target_cannot_be_followed_from_a_stale_route() {
    // Arrange
    let (mut world, mut player, mut execution) = fixture();
    world.maps.get_mut("test").unwrap().floor_items.clear();
    // Act
    let result = advance_navigation(&mut execution, &mut player, &world, 40);
    // Assert
    assert_eq!(result, NavigationAdvance::TargetLost);
    assert_eq!((player.location.x, player.location.y), (200, 200));
}

#[test]
fn occupied_bag_observation_counts_entries_not_quantity_or_capacity() {
    // Arrange
    let (world, mut player, _) = fixture();
    player.inventory.bag = vec![
        Some(ItemSlot {
            name: "铁矿石".into(),
            quantity: 9999,
            ..Default::default()
        }),
        None,
        Some(ItemSlot {
            name: "孔雀石".into(),
            quantity: 3,
            ..Default::default()
        }),
        None,
    ];
    // Act
    let observed = observe_world(&player, &world);
    // Assert
    assert_eq!(observed.player.occupied_bag_slots, 2);
}
