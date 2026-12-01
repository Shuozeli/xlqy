use crate::testing::{combat, grid_digest, hero_world, hold, map_resource_frame, MAP};

#[test]
fn the_scene_draws_the_hero_where_the_touch_walker_is() {
    // Arrange
    let mut client = hero_world(&combat(&[], &[]));
    client.on_map_digest(&grid_digest(80, 120, &[]));
    hold(&mut client, 500, |_| (1.0, 0.0));

    // Act
    let scene = super::project_scene(&client).expect("scene");

    // Assert
    let walker = client.game().hero().walker().display_pos();
    assert_eq!(
        (scene.player.x, scene.player.y),
        (walker.x.round() as i32, walker.y.round() as i32)
    );
    assert!(scene.player.x > 1_050 && scene.player.moving);
    assert_eq!(scene.player.direction, 6, "east");
}

#[test]
fn monsters_carry_their_tap_action_and_hp() {
    // Arrange
    let client = hero_world(&combat(&[("m1", 1_100, 1_000)], &["s1"]));

    // Act
    let scene = super::project_scene(&client).expect("scene");

    // Assert
    let monster = &scene.entities[0];
    assert_eq!(
        (monster.id.as_str(), monster.tap.as_str(), monster.hp),
        ("m1", "attack", 30)
    );
    assert_eq!(scene.quick_skills[0], "s1");
    assert_eq!(scene.skills[0].quick_slot, 1);
}

#[test]
fn the_current_maps_frame_is_projected_and_another_maps_is_dropped() {
    // Arrange
    let mut client = hero_world(&combat(&[], &[]));

    // Act
    client.on_map_resource(&map_resource_frame("苏州"));
    let foreign = super::project_map_resource(&client);
    client.on_map_resource(&map_resource_frame(MAP));
    let current = super::project_map_resource(&client).expect("map frame");

    // Assert
    assert_eq!(foreign, None);
    assert_eq!(
        (current.tile_cols, current.tile_indices.clone()),
        (2, vec![1, 2])
    );
    let house = &current.scene_objects[0];
    assert_eq!(
        (house.sprite.as_str(), house.sort_y),
        ("static/png/source/image/杭州城/房子_f000.png", 180)
    );
    assert_eq!(client.rejected_frames(), 1);
}
