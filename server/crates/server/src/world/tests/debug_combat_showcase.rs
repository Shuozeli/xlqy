use super::*;
use crate::passability::MAP_OBST;

fn fixture() -> World {
    let mut world = validation_world();
    world
        .data_mut()
        .passability
        .insert_test_map("测试地图", 4, 4, vec![0; 16]);
    world
        .maps
        .insert("测试地图".into(), MapInstance::new("测试地图".into()));
    let source = template("玄灵兽");
    world
        .data_mut()
        .npc_templates
        .insert(source.template_id.clone(), source.into());
    world
        .replace_debug_combat_showcase("测试地图", "玄灵兽", 424, 16, 1, true)
        .unwrap();
    world
}

#[test]
fn relocation_preserves_identity_and_broadcasts_the_authoritative_point() {
    // Arrange
    let mut world = fixture();
    let before = world.maps["测试地图"].npcs[0].clone();
    let route = NpcNavigationRoute::start(
        &mut NpcNavigationState {
            entity_kind: before.entity_kind,
            x: before.x,
            y: before.y,
            direction: before.direction,
            state: before.state,
            speed: before.template.speed.max(1),
            flying: before.template.flying,
        },
        "测试地图",
        (160, 80),
        &world.data.passability,
    )
    .unwrap();
    let map = world.maps.get_mut("测试地图").unwrap();
    map.install_npc_route(before.id.clone(), route);
    let mut events = map.subscribe();

    // Act
    let view = world
        .relocate_debug_combat_showcase("测试地图", "玄灵兽", 0, 96, 48)
        .unwrap();

    // Assert
    assert_eq!(view.id, before.id);
    assert_eq!((view.x, view.y), (96, 48));
    let map = &world.maps["测试地图"];
    assert_eq!((map.npcs[0].x, map.npcs[0].y), (96, 48));
    assert_eq!((map.npcs[0].home_x, map.npcs[0].home_y), (96, 48));
    assert!(!map.npc_routes.contains_key(&before.id));
    assert!(matches!(
        events.try_recv(),
        Ok(S2cMsg::NpcChanged { npc }) if npc.id == before.id && (npc.x, npc.y) == (96, 48)
    ));
}

#[test]
fn rejected_relocation_does_not_move_an_existing_actor() {
    // Arrange
    let mut world = fixture();
    let before = world.maps["测试地图"].npcs[0].clone();
    world
        .data_mut()
        .passability
        .insert_test_map("测试地图", 4, 4, vec![MAP_OBST; 16]);

    // Act
    let result = world.relocate_debug_combat_showcase("测试地图", "玄灵兽", 0, 96, 48);

    // Assert
    assert!(result.is_err());
    let after = &world.maps["测试地图"].npcs[0];
    assert_eq!(
        (after.id.as_str(), after.x, after.y),
        (before.id.as_str(), before.x, before.y)
    );
}
