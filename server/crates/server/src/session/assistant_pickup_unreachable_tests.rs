//! A drop without a way to it must not hold the character for its whole life
//! of 90 seconds (seen four times in the play tests, 79 to 85 walks each).
#![cfg(test)]
use super::*;
use crate::assistant::NavigationExecution;

/// The assistant is walking somewhere else, in the enclosed cell of the
/// fixture, when the drop comes into its sight.
async fn walking() -> (PlayerState, SharedWorld, SessionVisibility, FloorItemView) {
    let (mut player, world, visibility, item) = fixture().await;
    player.entity_state = EntityState::Run;
    player.move_running = true;
    {
        let mut world = world.lease().await;
        let runtime = world.assistant_runtimes.get_mut(&player.name).unwrap();
        runtime.pending_navigation_id = Some(900);
        let route = NavigationExecution {
            movement_id: 1,
            reaffirm_seq: 0,
            navigation_id: 900,
            run_id: runtime.run_id,
            runtime_revision: runtime.revision,
            map_id: player.map.clone(),
            target_entity_id: String::new(),
            route_destination: (1_000, 48),
            pending_destination: None,
            fixed_destination: Some((1_000, 48)),
            desired_range_x: 0,
            desired_range_y: 0,
            desired_distance: None,
            waypoints: vec![(1_000, 48)],
            waypoint_index: 0,
            last_accepted_checkpoint: (player.x, player.y),
            // The route does not advance before the decision.
            last_advanced_at_ms: u64::MAX,
            speed: 4,
            presentation_replan: None,
            next_route: None,
        };
        world
            .assistant_navigations
            .insert(player.name.clone(), route);
    }
    (player, world, visibility, item)
}

fn refused(world: &World, player: &PlayerState) -> u64 {
    let failures = &world.assistant_runtimes[&player.name].statistics.failures;
    failures
        .get("navigation-unreachable")
        .copied()
        .unwrap_or_default()
}

#[tokio::test]
async fn an_unreachable_drop_seen_on_a_walk_is_given_up_like_one_seen_standing() {
    // Arrange
    let (mut player, world, mut visibility, item) = walking().await;

    // Act: the walk is called off for the drop, and there is no way to it.
    let frames = tick(&mut player, &world, &mut visibility).await;

    // Assert
    assert!(
        frames
            .iter()
            .any(|frame| matches!(frame, S2cMsg::ActorMotionStopped { .. })),
        "{frames:?}"
    );
    assert!(frames.iter().any(|frame| matches!(frame, S2cMsg::FloorItem { item: removed, appeared: false } if removed.id == item.id)), "{frames:?}");
    assert_eq!(player.entity_state, EntityState::Stand);
    let world = world.lease().await;
    assert_eq!(refused(&world, &player), 1);
    assert_eq!(
        world.maps["test"].floor_items.len(),
        1,
        "others may take it"
    );
}

#[tokio::test]
async fn a_running_character_asks_for_an_unreachable_drop_only_a_few_times() {
    // Arrange: a Run without a route of the assistant. The drop stays in the
    // list of a character that runs.
    let (mut player, world, mut visibility, item) = fixture().await;
    player.entity_state = EntityState::Run;
    player.move_running = true;

    // Act
    for _ in 0..60 {
        tick(&mut player, &world, &mut visibility).await;
    }

    // Assert
    assert_eq!(refused(&*world.lease().await, &player), 5);
    assert_eq!(visibility.source_floor_items("test")[0].id, item.id);
}
