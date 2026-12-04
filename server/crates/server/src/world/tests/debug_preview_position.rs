use super::*;
use crate::passability::MAP_OBST;

fn fixture(cells: Vec<u16>) -> (World, String) {
    let mut world = validation_world();
    world
        .data_mut()
        .passability
        .insert_test_map("测试地图", 4, 4, cells);
    world
        .maps
        .insert("测试地图".into(), MapInstance::new("测试地图".into()));
    let mut source = template("刺猬");
    source.fixed_position = true;
    let id = source.template_id.clone();
    world
        .data_mut()
        .npc_templates
        .insert(id.clone(), source.into());
    (world, id)
}

#[test]
fn blocked_preview_uses_passable_home_and_survives_lifecycle_without_reset() {
    // Arrange: only one legal source cell, away from the requested point.
    let mut cells = vec![MAP_OBST; 16];
    cells[5] = 0;
    let (mut world, template) = fixture(cells);

    world
        .replace_debug_actor_preview("测试地图", &template, "actor", 32, 16)
        .unwrap();
    let map = world.maps.get_mut("测试地图").unwrap();
    let npc = &mut map.npcs[0];
    npc.hp -= 1;
    let hp = npc.hp;
    let mut events = map.subscribe();
    let mut rng = rand::rngs::mock::StepRng::new(0, 0);
    // Act
    let reset = map.process_source_npc_lifecycle(10, &world.data.passability, &mut rng);
    // Assert: the production lifecycle must not delete/heal this living actor.
    assert!(reset.is_empty());
    let npc = &map.npcs[0];
    assert_eq!((npc.x, npc.y), (96, 48));
    assert_eq!((npc.home_x, npc.home_y), (96, 48));
    assert_eq!(map.npcs[0].hp, hp);
    assert!(events.try_recv().is_err());
}

#[test]
fn passable_preview_preserves_requested_coordinates() {
    // Arrange
    let (mut world, template) = fixture(vec![0; 16]);
    // Act
    world
        .replace_debug_actor_preview("测试地图", &template, "actor", 81, 43)
        .unwrap();
    // Assert
    let npc = &world.maps["测试地图"].npcs[0];
    assert_eq!((npc.x, npc.y, npc.home_x, npc.home_y), (81, 43, 81, 43));
}

#[test]
fn unplaceable_preview_fails_before_replacing_existing_actor() {
    // Arrange
    let (mut world, template) = fixture(vec![0; 16]);
    world
        .replace_debug_actor_preview("测试地图", &template, "actor", 32, 16)
        .unwrap();
    world.maps.get_mut("测试地图").unwrap().npcs[0].hp = 73;
    world
        .data_mut()
        .passability
        .insert_test_map("测试地图", 4, 4, vec![MAP_OBST; 16]);
    // Act
    let result = world.replace_debug_actor_preview("测试地图", &template, "actor", 96, 48);
    // Assert
    assert!(result.is_err());
    let npcs = &world.maps["测试地图"].npcs;
    assert_eq!(npcs.len(), 1);
    assert_eq!((npcs[0].x, npcs[0].y, npcs[0].hp), (32, 16, 73));
}
