//! Parity review M2: KmNpc::SetObst(NPC_OBST) marks every standing living
//! actor in the walker's on-foot grid, so player paths route around it.

use super::*;

const MAP: &str = "占位寻路图";

fn center(col: u16, row: u16) -> (u16, u16) {
    (col * 64 + 32, row * 32 + 16)
}

fn occupancy_world() -> World {
    let mut passability = PassabilityMap::new();
    passability.insert_test_map(MAP, 5, 3, vec![0; 15]);
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        passability,
        MountCatalogue::default(),
    );
    world.maps.insert(MAP.into(), MapInstance::new(MAP.into()));
    world
}

fn add_npc(world: &mut World, spawn_id: &str, at: (u16, u16), state: EntityState) {
    let mut npc = instance("占位怪", spawn_id);
    npc.x = at.0;
    npc.y = at.1;
    npc.state = state;
    world.maps.get_mut(MAP).unwrap().npcs.push(npc);
}

fn add_player<'a>(
    world: &'a mut World,
    name: &str,
    map: &str,
    at: (u16, u16),
) -> &'a mut PlayerState {
    world.online.insert(
        name.into(),
        PlayerState {
            name: name.into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: map.into(),
                x: at.0,
                y: at.1,
                ..Default::default()
            },
            ..PlayerState::default()
        },
    );
    world.online.get_mut(name).unwrap()
}

#[test]
fn path_occupancy_marks_standing_npcs_and_standing_players_on_the_walkers_map() {
    // Arrange
    let mut world = occupancy_world();
    add_npc(
        &mut world,
        "npc-spawn/test/standing",
        center(1, 0),
        EntityState::Stand,
    );
    add_player(&mut world, "站立玩家", MAP, center(3, 2));

    // Act
    let occupancy = source_player_path_occupancy(&world, MAP, false);

    // Assert
    assert!(occupancy.contains_point(center(1, 0).0, center(1, 0).1));
    assert!(occupancy.contains_point(center(3, 2).0, center(3, 2).1));
    assert!(!occupancy.contains_point(center(0, 0).0, center(0, 0).1));
}

#[test]
fn path_occupancy_skips_moving_npcs_running_or_dead_players_and_other_maps() {
    // Arrange
    let mut world = occupancy_world();
    add_npc(
        &mut world,
        "npc-spawn/test/running",
        center(1, 0),
        EntityState::Run,
    );
    add_npc(
        &mut world,
        "npc-spawn/test/dead",
        center(1, 1),
        EntityState::Dead,
    );
    add_player(&mut world, "跑动玩家", MAP, center(2, 0))
        .motion
        .move_running = true;
    add_player(&mut world, "死亡玩家", MAP, center(2, 1))
        .actor
        .dead = true;
    add_player(&mut world, "他图玩家", "别的地图", center(2, 2));

    // Act
    let occupancy = source_player_path_occupancy(&world, MAP, false);

    // Assert
    for (col, row) in [(1, 0), (1, 1), (2, 0), (2, 1), (2, 2)] {
        let (x, y) = center(col, row);
        assert!(!occupancy.contains_point(x, y), "cell {col},{row}");
    }
}

#[test]
fn mounted_walkers_get_no_actor_occupancy() {
    // Arrange
    let mut world = occupancy_world();
    add_npc(
        &mut world,
        "npc-spawn/test/standing",
        center(2, 1),
        EntityState::Stand,
    );
    add_player(&mut world, "站立玩家", MAP, center(3, 1));

    // Act
    let occupancy = source_player_path_occupancy(&world, MAP, true);

    // Assert
    assert!(!occupancy.contains_point(center(2, 1).0, center(2, 1).1));
    assert!(!occupancy.contains_point(center(3, 1).0, center(3, 1).1));
}

#[test]
fn player_path_routes_around_a_standing_npc_in_its_way() {
    // Arrange
    let mut world = occupancy_world();
    let blocker = center(2, 1);
    add_npc(
        &mut world,
        "npc-spawn/test/blocker",
        blocker,
        EntityState::Stand,
    );
    let start = center(0, 1);
    let end = center(4, 1);
    let open_path = world
        .data
        .passability
        .find_source_path(MAP, start.0, start.1, end.0, end.1, false)
        .expect("open path");
    assert!(open_path.waypoints.contains(&blocker));
    let occupancy = source_player_path_occupancy(&world, MAP, false);

    // Act
    let path = world
        .data
        .passability
        .find_source_path_with_occupancy(MAP, start.0, start.1, end.0, end.1, false, &occupancy)
        .expect("detour path");

    // Assert
    assert_eq!(path.effective_end, end);
    assert!(!path.waypoints.contains(&blocker));
}
