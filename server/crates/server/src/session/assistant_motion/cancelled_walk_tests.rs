//! The assistant calls a walk off: the character stands and can be sent on.
//! Found by the play tests: he stayed in Run without a route, and each later
//! walk was taken for a repeat of that Run, for 22 seconds in one case.
use super::dorun_continuation_tests::{chase_intent, fixture};
use super::{cancel_navigation, chase, roam};
use crate::assistant::{Intent, Phase};
use crate::session::{assistant_cast::SessionPort, world_job};
use crate::world::{SessionVisibility, SharedWorld};
use xlqy3_shared::models::{EntityState, PlayerState, S2cMsg};

/// One command of the assistant, as the session carries it out.
async fn command(world: &SharedWorld, player: &mut PlayerState, intent: &Intent, now_ms: u64) {
    let mut visibility = SessionVisibility::new(&player.name, &player.map, player.x, player.y, &[]);
    let (mut revision, mut map_rx) = (0, None);
    let mut port = SessionPort {
        account: "cancelled-walk",
        revision: &mut revision,
        player,
        world,
        storage_url: "invalid://no-storage",
        map_rx: &mut map_rx,
        visibility: &mut visibility,
        response: crate::session::Out::new(),
    };
    match intent {
        Intent::NavigateToRoam { .. } => roam(&mut port, intent, now_ms).await.unwrap(),
        _ => chase(&mut port, intent, now_ms).await.unwrap(),
    }
}

async fn cancel(world: &SharedWorld, player: &mut PlayerState, navigation: u64) -> Option<S2cMsg> {
    world_job::run(world, player, |world, name| {
        world_job::with_player(world, name, |world, player| {
            cancel_navigation(player, world, navigation, 2_000)
        })
    })
    .await
}

/// The hero runs after his monster, under navigation 1.
async fn chasing() -> (SharedWorld, PlayerState) {
    let (world, mut player, target) = fixture();
    let intent = {
        let world = world.lease().await;
        chase_intent(&world.assistant_runtimes[&player.name], 1, &target)
    };
    command(&world, &mut player, &intent, 1_000).await;
    assert_eq!(player.entity_state, EntityState::Run);
    (world, player)
}

/// The reducer asks for a walk around.
async fn wants_to_roam(world: &SharedWorld, player: &PlayerState, navigation_id: u64) -> Intent {
    let mut world = world.lease().await;
    let runtime = world.assistant_runtimes.get_mut(&player.name).unwrap();
    runtime.target = None;
    runtime.phase = Phase::Pursuing;
    runtime.pending_navigation_id = Some(navigation_id);
    Intent::NavigateToRoam {
        run_id: runtime.run_id,
        revision: runtime.revision,
        navigation_id,
        allow_auto_mount: false,
    }
}

#[tokio::test]
async fn a_cancelled_walk_leaves_the_character_standing() {
    // Arrange
    let (world, mut player) = chasing().await;
    let place = (player.x, player.y);

    // Act
    let stopped = cancel(&world, &mut player, 1).await;

    // Assert: his own copy and the one the others see.
    assert!(matches!(stopped, Some(S2cMsg::ActorMotionStopped { .. })));
    let world = world.lease().await;
    for hero in [&player, &world.online[&player.name]] {
        assert_eq!(hero.entity_state, EntityState::Stand);
        assert!(!hero.move_running);
        assert_eq!((hero.x, hero.y), place);
    }
}

#[tokio::test]
async fn a_walk_around_after_a_cancelled_walk_is_carried_out() {
    // Arrange
    let (world, mut player) = chasing().await;
    world.lease().await.debug_random_seed = Some(0);
    cancel(&world, &mut player, 1).await;

    // Act: one wish a second. A random point may have no way to it, so a few
    // of them count.
    let mut walks_at = None;
    for second in 2..12 {
        let intent = wants_to_roam(&world, &player, second).await;
        command(&world, &mut player, &intent, second * 1_000).await;
        if world
            .lease()
            .await
            .assistant_navigations
            .contains_key(&player.name)
        {
            walks_at = Some(second);
            break;
        }
    }

    // Assert
    let walks_at = walks_at.expect("the character stood still for ten seconds");
    assert_eq!(player.entity_state, EntityState::Run);
    let world = world.lease().await;
    let route = &world.assistant_navigations[&player.name];
    assert_eq!(route.navigation_id, walks_at);
}

#[tokio::test]
async fn a_run_of_the_player_himself_is_not_stopped() {
    // Arrange: he runs himself, and the assistant has no route.
    let (world, mut player, _) = fixture();
    player.entity_state = EntityState::Run;
    player.move_running = true;
    world_job::publish(&world, &player).await;

    // Act
    let stopped = cancel(&world, &mut player, 1).await;

    // Assert
    assert!(stopped.is_none());
    assert_eq!(player.entity_state, EntityState::Run);
    assert!(player.move_running);
}
