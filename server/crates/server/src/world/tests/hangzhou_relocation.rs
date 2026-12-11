//! The 杭州城 fallback / 回城复活 point (6500,8400) is a wall cell. Repairing it
//! to the nearest passable cell put the player at (6496,8432): a two-cell
//! pocket whose only on-foot exit is the cell 铁铺掌柜 (6587,8428) stands on,
//! so every source FindPath out of it (client and server) failed and the hero
//! could not move (found on the Pixel 10a, 2026-11-29). A repaired position
//! must be open: passable and connected to more than a pocket.

use super::*;
use crate::passability::SourceNpcOccupancy;
use crate::session::lifecycle::{relocate_blocked_player, RELOCATION_MIN_OPEN_CELLS};
use std::path::Path;

const MAP: &str = "杭州城";
const FALLBACK: (u16, u16) = (6_500, 8_400);
const POCKET: (u16, u16) = (6_496, 8_432);
const SMITH: (u16, u16) = (6_587, 8_428);

fn hangzhou_with_smith() -> World {
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        PassabilityMap::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")),
        MountCatalogue::default(),
    );
    let mut smith = instance("铁铺掌柜", "npc-spawn/华东/杭州城/relocation");
    smith.entity_kind = EntityKind::FriendlyNpc;
    smith.state = EntityState::Stand;
    (smith.x, smith.y) = SMITH;
    let mut map = MapInstance::new(MAP.into());
    map.npcs.push(smith);
    world.maps.insert(MAP.into(), map);
    world
}

fn smith_occupancy() -> SourceNpcOccupancy {
    let mut occupancy = SourceNpcOccupancy::default();
    occupancy.mark(SMITH.0, SMITH.1);
    occupancy
}

fn player_at((x, y): (u16, u16)) -> PlayerState {
    PlayerState {
        name: "回城者".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: MAP.into(),
            x: x,
            y: y,
            ..Default::default()
        },
        ..PlayerState::default()
    }
}

/// A source path with the smith standing leads somewhere from `from`.
fn can_walk_out(world: &World, from: (u16, u16)) -> bool {
    let occupancy = smith_occupancy();
    [(7_000, 8_432), (6_000, 8_600), (6_500, 9_000)]
        .iter()
        .any(|to| {
            world
                .data
                .passability
                .find_source_path_with_occupancy(MAP, from.0, from.1, to.0, to.1, false, &occupancy)
                .is_some_and(|path| path.waypoints.len() > 2)
        })
}

#[test]
fn the_pocket_beside_the_smith_is_passable_but_sealed() {
    // Arrange
    let world = hangzhou_with_smith();

    // Act
    let passable = world
        .data
        .passability
        .is_passable(MAP, POCKET.0, POCKET.1, false);
    let open = world.data.passability.is_open_point(
        MAP,
        POCKET.0,
        POCKET.1,
        false,
        &smith_occupancy(),
        RELOCATION_MIN_OPEN_CELLS,
    );

    // Assert
    assert!(!world
        .data
        .passability
        .is_passable(MAP, FALLBACK.0, FALLBACK.1, false));
    assert!(passable && !open);
    assert!(!can_walk_out(&world, POCKET));
}

#[test]
fn the_blocked_fallback_is_repaired_to_a_point_the_player_can_walk_from() {
    // Arrange
    let world = hangzhou_with_smith();
    let mut player = player_at(FALLBACK);

    // Act
    relocate_blocked_player(&world, &mut player);

    // Assert
    let at = (player.location.x, player.location.y);
    assert_ne!(at, POCKET);
    assert!(
        world.data.passability.is_passable(MAP, at.0, at.1, false),
        "{at:?}"
    );
    assert!(can_walk_out(&world, at), "{at:?}");
}

#[test]
fn a_save_already_sealed_in_the_pocket_is_moved_out() {
    // Arrange
    let world = hangzhou_with_smith();
    let mut player = player_at(POCKET);

    // Act
    relocate_blocked_player(&world, &mut player);

    // Assert
    let at = (player.location.x, player.location.y);
    assert_ne!(at, POCKET);
    assert!(can_walk_out(&world, at), "{at:?}");
}

#[test]
fn an_open_position_is_kept() {
    // Arrange
    let world = hangzhou_with_smith();
    let mut player = player_at((18_184, 5_944));

    // Act
    relocate_blocked_player(&world, &mut player);

    // Assert
    assert_eq!((player.location.x, player.location.y), (18_184, 5_944));
}

#[test]
fn a_player_ringed_by_standing_players_and_a_monster_is_not_relocated() {
    // Arrange: every neighbouring cell of an open point holds a standing
    // player, and a standing enemy sits on one of them. They move away, so
    // they must not count as walls.
    let mut world = hangzhou_with_smith();
    let open = (18_184, 5_944);
    let neighbours = [
        (-64, -32),
        (0, -32),
        (64, -32),
        (-64, 0),
        (64, 0),
        (-64, 32),
        (0, 32),
        (64, 32),
    ];
    for (index, (dx, dy)) in neighbours.iter().enumerate() {
        let other = player_at((
            (i32::from(open.0) + dx) as u16,
            (i32::from(open.1) + dy) as u16,
        ));
        let name = format!("围观者{index}");
        world
            .online
            .insert(name.clone(), PlayerState { name, ..other });
    }
    let mut enemy = instance("山鸡", "npc-spawn/华东/杭州城/relocation-enemy");
    enemy.entity_kind = EntityKind::Enemy;
    enemy.state = EntityState::Stand;
    (enemy.x, enemy.y) = (open.0 + 64, open.1);
    world.maps.get_mut(MAP).unwrap().npcs.push(enemy);
    let mut player = player_at(open);

    // Act
    relocate_blocked_player(&world, &mut player);

    // Assert
    assert_eq!((player.location.x, player.location.y), open);
}
