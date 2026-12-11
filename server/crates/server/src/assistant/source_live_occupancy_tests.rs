use crate::{
    assistant::{
        advance_navigation_visible, plan_navigation_with_occupancy,
        source_actor_occupies_on_foot, source_visible_npc_occupancy, ActivityKind, Intent,
        NavigationAdvance,
    },
    passability::PassabilityMap,
    world::{npc_view, player_view, SessionVisibility, World},
};
use std::collections::HashMap;
use xlqy3_shared::models::{EntityState, NpcTemplate, PlayerState};

fn center(col: u16) -> (u16, u16) {
    (col * 64 + 32, 16)
}

fn fixture() -> (World, PlayerState, SessionVisibility, String) {
    let mut passability = PassabilityMap::new();
    passability.insert_test_map("corridor", 7, 1, vec![0; 7]);
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        passability,
        crate::mounts::MountCatalogue::default(),
    );
    for name in ["target", "blocker"] {
        world.data_mut().npc_templates.insert(
            name.into(),
            NpcTemplate {
                name: name.into(),
                source_class: 4,
                life_max: 100,
                ..Default::default()
            }
            .into(),
        );
    }
    world.spawn_map(
        "corridor",
        &[
            ("target".into(), 1, center(6).0, center(6).1),
            ("blocker".into(), 1, center(3).0, center(3).1),
        ],
    );
    let target_id = world.maps["corridor"].npcs[0].id.clone();
    let player = PlayerState {
        name: "OccupancyTester".into(),
        location: xlqy3_shared::models::PlayerLocation { map: "corridor".into(), x: center(0).0, y: center(0).1, ..Default::default() },
        derived: xlqy3_shared::models::DerivedStats { speed: 2, ..Default::default() },
        actor: xlqy3_shared::models::ActorState { entity_state: EntityState::Stand, ..Default::default() },
        ..Default::default()
    };
    let views = world.maps["corridor"]
        .npcs
        .iter()
        .map(npc_view)
        .collect::<Vec<_>>();
    let visibility = SessionVisibility::new(&player.name, &player.location.map, player.location.x, player.location.y, &views);
    (world, player, visibility, target_id)
}

fn intent(target_id: String) -> Intent {
    Intent::NavigateToEntity {
        run_id: 1,
        revision: 1,
        navigation_id: 1,
        activity: ActivityKind::Combat,
        target_entity_id: target_id,
        desired_range_x: 0,
        desired_range_y: 0,
        desired_distance: None,
    }
}

#[test]
fn live_visible_npc_state_replans_around_occupied_then_vacated_corridor() {
    // Arrange: same player and target coordinates, but an introduced NPC may
    // leave its on-foot obstacle cell between two FindPath calls.
    let (mut world, player, visibility, target_id) = fixture();
    let intent = intent(target_id);
    let occupied = source_visible_npc_occupancy(&player, &world, &visibility);

    // Act
    let (blocked, _) =
        plan_navigation_with_occupancy(&player, &world, &intent, 1, 0, &occupied).unwrap();
    world.maps.get_mut("corridor").unwrap().npcs[1].state = EntityState::Run;
    let vacated = source_visible_npc_occupancy(&player, &world, &visibility);
    let (clear, _) =
        plan_navigation_with_occupancy(&player, &world, &intent, 2, 0, &vacated).unwrap();

    // Assert
    assert!(occupied.contains_point(center(3).0, center(3).1));
    assert!(!vacated.contains_point(center(3).0, center(3).1));
    assert_eq!(blocked.waypoints.last(), Some(&center(2)));
    assert_eq!(clear.waypoints.last(), Some(&center(6)));
}

#[test]
fn actor_not_introduced_to_this_connection_cannot_block_its_source_path() {
    // Arrange: the server has a standing NPC, but the original client's map
    // list has only received the target introduction.
    let (world, player, _, target_id) = fixture();
    let target_view = npc_view(&world.maps["corridor"].npcs[0]);
    let visibility = SessionVisibility::new(
        &player.name,
        &player.location.map,
        player.location.x,
        player.location.y,
        &[target_view],
    );
    let intent = intent(target_id);

    // Act
    let occupied = source_visible_npc_occupancy(&player, &world, &visibility);
    let (route, _) =
        plan_navigation_with_occupancy(&player, &world, &intent, 1, 0, &occupied).unwrap();

    // Assert
    assert!(!occupied.contains_point(center(3).0, center(3).1));
    assert_eq!(route.waypoints.last(), Some(&center(6)));
}

#[test]
fn introduced_remote_player_occupies_cell_until_running_or_dead() {
    // Arrange: a remote MPC is in this connection's introduced player list.
    let (mut world, player, _, _) = fixture();
    let remote = PlayerState {
        name: "OtherPlayer".into(),
        location: xlqy3_shared::models::PlayerLocation { map: player.location.map.clone(), x: center(2).0, y: center(2).1, ..Default::default() },
        actor: xlqy3_shared::models::ActorState { entity_state: EntityState::Stand, ..Default::default() },
        ..Default::default()
    };
    let view = player_view(&remote, &world.data);
    world.online.insert(remote.name.clone(), remote.clone());
    let visibility = SessionVisibility::new(&player.name, &player.location.map, player.location.x, player.location.y, &[view]);

    // Act
    let standing = source_visible_npc_occupancy(&player, &world, &visibility);
    world.online.get_mut(&remote.name).unwrap().actor.entity_state = EntityState::Run;
    let running = source_visible_npc_occupancy(&player, &world, &visibility);
    world.online.get_mut(&remote.name).unwrap().actor.dead = true;
    let dead = source_visible_npc_occupancy(&player, &world, &visibility);

    // Assert
    assert!(standing.contains_point(center(2).0, center(2).1));
    assert!(!running.contains_point(center(2).0, center(2).1));
    assert!(!dead.contains_point(center(2).0, center(2).1));
}

#[test]
fn live_npc_entering_a_planned_waypoint_stops_source_run() {
    // Arrange: the route was planned while the blocker was running, then the
    // blocker stood at its next waypoint before OnRun advances another frame.
    let (mut world, mut player, visibility, target_id) = fixture();
    world.maps.get_mut("corridor").unwrap().npcs[1].state = EntityState::Run;
    let occupancy = source_visible_npc_occupancy(&player, &world, &visibility);
    let (mut route, _) =
        plan_navigation_with_occupancy(&player, &world, &intent(target_id), 1, 0, &occupancy)
            .unwrap();
    (player.location.x, player.location.y) = center(2);
    route.waypoint_index = 2;
    world.maps.get_mut("corridor").unwrap().npcs[1].state = EntityState::Stand;

    // Act
    let blocked = advance_navigation_visible(&mut route, &mut player, &world, &visibility, 40);

    // Assert
    assert_eq!(blocked, NavigationAdvance::Blocked);
    assert_eq!((player.location.x, player.location.y), center(2));
}

#[test]
fn source_actor_obstacle_states_exclude_run_jump_death() {
    // Arrange
    let occupied = [
        EntityState::Stand,
        EntityState::MountedStand,
        EntityState::Sit,
        EntityState::Attack,
        EntityState::Dig,
        EntityState::Gather,
        EntityState::Magic,
    ];
    let vacated = [
        EntityState::Run,
        EntityState::MountedRun,
        EntityState::Jump,
        EntityState::Dead,
    ];

    // Act
    let occupied_results = occupied.map(source_actor_occupies_on_foot);
    let vacated_results = vacated.map(source_actor_occupies_on_foot);

    // Assert
    assert!(occupied_results.into_iter().all(|value| value));
    assert!(vacated_results.into_iter().all(|value| !value));
}
