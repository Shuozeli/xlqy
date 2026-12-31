//! Nobody occupies a cell: a walker passes straight through standing NPCs,
//! monsters and players. Only the map's walls block or bend a route.

use super::*;
use crate::session::lifecycle::relocate_blocked_player;

const MAP: &str = "占位寻路图";

fn center(col: u16, row: u16) -> (u16, u16) {
    (col * 64 + 32, row * 32 + 16)
}

/// A corridor one cell high, so a standing character leaves no way around.
fn corridor_with_a_crowd() -> World {
    let mut passability = PassabilityMap::new();
    passability.insert_test_map(MAP, 30, 1, vec![0; 30]);
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        passability,
        MountCatalogue::default(),
    );
    let mut map = MapInstance::new(MAP.into());
    for (col, kind) in [(1, EntityKind::FriendlyNpc), (2, EntityKind::Enemy)] {
        let mut npc = instance("占位怪", &format!("npc-spawn/test/{col}"));
        npc.entity_kind = kind;
        npc.state = EntityState::Stand;
        (npc.x, npc.y) = center(col, 0);
        map.npcs.push(npc);
    }
    world.maps.insert(MAP.into(), map);
    let bystander = player_at("站立玩家", center(3, 0));
    world.online.insert(bystander.name.clone(), bystander);
    world
}

fn player_at(name: &str, (x, y): (u16, u16)) -> PlayerState {
    PlayerState {
        name: name.into(),
        map: MAP.into(),
        x,
        y,
        ..PlayerState::default()
    }
}

#[test]
fn a_route_goes_straight_through_a_standing_npc_monster_and_player() {
    // Arrange
    let world = corridor_with_a_crowd();
    let (start, end) = (center(0, 0), center(5, 0));

    // Act
    let path = world
        .data
        .passability
        .find_source_path(MAP, start.0, start.1, end.0, end.1, false)
        .expect("route");

    // Assert
    let straight: Vec<_> = (1..=5).map(|col| center(col, 0)).collect();
    assert_eq!(path.waypoints, straight);
    assert!(!path.target_was_blocked);
}

#[test]
fn a_player_whose_only_exit_is_a_standing_npc_is_not_moved_away() {
    // Arrange: the corridor ends at column 0 and the NPC stands at column 1.
    let world = corridor_with_a_crowd();
    let mut player = player_at("回城者", center(0, 0));

    // Act
    relocate_blocked_player(&world, &mut player);

    // Assert
    assert_eq!((player.x, player.y), center(0, 0));
}
