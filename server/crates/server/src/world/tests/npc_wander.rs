//! Source `NpcRandomRun` idle wander (GameClient/Src/GameMain.cpp:3776-3805).
use super::*;
use crate::world::npc_wander::source_wander_cell;

const MAP: &str = "测试地图";

fn scene(passable: bool) -> (MapInstance, PassabilityMap) {
    let mut map = MapInstance::new(MAP.into());
    let mut npc = instance("山鸡", "npc-spawn/wander/one");
    npc.x = 1_056;
    npc.y = 784;
    npc.template_mut().speed = 2;
    map.npcs.push(npc);
    let mut terrain = PassabilityMap::new();
    if passable {
        terrain.insert_test_map(MAP, 64, 64, vec![0; 64 * 64]);
    } else {
        // Only the top-left cell is free: every roll lands on an obstacle.
        terrain.insert_test_map(MAP, 1, 1, vec![0]);
    }
    (map, terrain)
}

/// Run the source 4 s call `calls` times with a fixed seed.
fn wander_calls(
    map: &mut MapInstance,
    terrain: &PassabilityMap,
    player: (u16, u16),
    calls: usize,
) -> Vec<String> {
    let mut rng = rand::rngs::StdRng::seed_from_u64(11);
    (0..calls)
        .filter_map(|_| map.source_npc_random_run(player.0, player.1, terrain, &mut rng))
        .collect()
}

#[test]
fn idle_monster_near_a_player_eventually_runs_to_a_snapped_free_cell() {
    // Arrange
    let (mut map, terrain) = scene(true);
    let mut events = map.subscribe();

    // Act: 1/10 per call, so 100 calls start at least one wander.
    let moved = wander_calls(&mut map, &terrain, (1_000, 800), 100);

    // Assert
    assert_eq!(moved.first(), Some(&map.npcs[0].id));
    assert_eq!(map.npcs[0].state, EntityState::Run);
    let plan = std::iter::from_fn(|| events.try_recv().ok())
        .find_map(|event| match event {
            S2cMsg::ActorMotionPlan { plan } => Some(plan),
            _ => None,
        })
        .expect("a wander publishes a typed motion plan");
    let end = plan.requested_destination.unwrap();
    assert_eq!((end.x % 64, end.y % 32), (32, 16));
    assert!(end.x.abs_diff(1_056) <= 300 + 64 && end.y.abs_diff(784) <= 200 + 32);
}

#[test]
fn a_wandering_monster_is_not_rerolled_while_its_route_runs() {
    // Arrange
    let (mut map, terrain) = scene(true);

    // Act
    let moved = wander_calls(&mut map, &terrain, (1_000, 800), 300);

    // Assert: the running NPC is no longer standing, so only one start.
    assert_eq!(moved.len(), 1);
}

#[test]
fn talk_npcs_and_resource_objects_never_wander() {
    for source_action in [0_u8, 3, 4, 5] {
        // Arrange
        let (mut map, terrain) = scene(true);
        map.npcs[0].source_action = source_action;

        // Act
        let moved = wander_calls(&mut map, &terrain, (1_000, 800), 200);

        // Assert
        assert!(moved.is_empty(), "ACT {source_action} must stay put");
    }
}

#[test]
fn a_monster_with_a_target_never_wanders() {
    // Arrange
    let (mut map, terrain) = scene(true);
    map.npcs[0].target_player = "玩家".into();

    // Act
    let moved = wander_calls(&mut map, &terrain, (1_000, 800), 200);

    // Assert
    assert!(moved.is_empty());
    assert_eq!((map.npcs[0].x, map.npcs[0].y), (1_056, 784));
}

#[test]
fn a_monster_outside_the_400_by_300_view_never_wanders() {
    // Arrange
    let (mut map, terrain) = scene(true);

    // Act: the player is exactly 400 px away (the source test is strict).
    let moved = wander_calls(&mut map, &terrain, (1_456, 784), 200);

    // Assert
    assert!(moved.is_empty());
}

#[test]
fn obstacle_cells_are_never_chosen() {
    // Arrange
    let (mut map, terrain) = scene(false);

    // Act
    let moved = wander_calls(&mut map, &terrain, (1_000, 800), 200);

    // Assert
    assert!(moved.is_empty());
    assert_eq!(map.npcs[0].state, EntityState::Stand);
}

#[test]
fn wander_cells_use_the_source_snap_and_reject_off_map_rolls() {
    // Arrange
    let origin = (100_u16, 50_u16);

    // Act
    let snapped = source_wander_cell(origin.0, origin.1, 7, -3);
    let off_map = source_wander_cell(origin.0, origin.1, -300, 0);

    // Assert
    assert_eq!(snapped, Some((96, 48)));
    assert_eq!(off_map, None);
}
