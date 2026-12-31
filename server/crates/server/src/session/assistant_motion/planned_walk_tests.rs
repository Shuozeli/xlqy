//! The 仙侣助手 between asking for a route and setting out on it.

use super::dorun_continuation_tests::{chase_intent, fixture};
use super::{chase, set_out};
use crate::assistant::walks::PlannedWalk;
use crate::assistant::Intent;
use crate::session::assistant_cast::SessionPort;
use crate::workers::NotReady;
use crate::world::{LaterStep, SessionVisibility, SharedWorld};
use tokio::sync::mpsc::Receiver;
use xlqy3_shared::models::{EntityState, PlayerState};

struct Waiting {
    world: SharedWorld,
    player: PlayerState,
    later: Receiver<LaterStep>,
}

fn port<'a>(
    world: &'a SharedWorld,
    player: &'a mut PlayerState,
    revision: &'a mut i64,
    map_rx: &'a mut Option<crate::world::MapSubscription>,
    visibility: &'a mut SessionVisibility,
) -> SessionPort<'a> {
    SessionPort {
        account: "planned-walk",
        revision,
        player,
        world,
        storage_url: "invalid://no-storage",
        map_rx,
        visibility,
        response: crate::session::Out::new(),
    }
}

impl Waiting {
    /// The hero wants to chase his monster; no worker has answered.
    async fn new() -> Self {
        let (world, player, target) = fixture();
        let later = {
            let mut world = world.lease().await;
            world.hold_workers();
            world.mailboxes.later.open_owned(&player.name)
        };
        let mut waiting = Self {
            world,
            player,
            later,
        };
        let intent = waiting.intent(&target).await;
        waiting.chase(&intent).await;
        waiting
    }

    async fn intent(&self, target: &str) -> Intent {
        let world = self.world.lease().await;
        chase_intent(&world.assistant_runtimes[&self.player.name], 1, target)
    }

    async fn chase(&mut self, intent: &Intent) {
        let mut visibility =
            SessionVisibility::new(&self.player.name, &self.player.map, 96, 80, &[]);
        let (mut revision, mut map_rx) = (0, None);
        let mut port = port(
            &self.world,
            &mut self.player,
            &mut revision,
            &mut map_rx,
            &mut visibility,
        );
        chase(&mut port, intent, 1_000).await.unwrap();
    }

    /// The worker answers, and the session takes the next step.
    async fn answered(&mut self, instead: Option<NotReady>) {
        self.world.lease().await.finish_held_jobs(instead);
        let planned: PlannedWalk = match self.later.try_recv() {
            Ok(LaterStep::Walk(planned)) => planned,
            other => panic!("{other:?}"),
        };
        let mut visibility =
            SessionVisibility::new(&self.player.name, &self.player.map, 96, 80, &[]);
        let (mut revision, mut map_rx) = (0, None);
        let mut port = port(
            &self.world,
            &mut self.player,
            &mut revision,
            &mut map_rx,
            &mut visibility,
        );
        set_out(&mut port, planned, 1_040).await.unwrap();
    }

    async fn walks(&self) -> bool {
        let world = self.world.lease().await;
        world.assistant_navigations.contains_key(&self.player.name)
    }

    /// The walk the assistant still counts on.
    async fn pending(&self) -> Option<u64> {
        let world = self.world.lease().await;
        world.assistant_runtimes[&self.player.name].pending_navigation_id
    }
}

#[tokio::test]
async fn the_hero_sets_out_when_the_route_is_there() {
    // Arrange
    let mut hero = Waiting::new().await;
    let before = (hero.player.entity_state, hero.walks().await);

    // Act
    hero.answered(None).await;

    // Assert
    assert_eq!(before, (EntityState::Stand, false));
    assert_eq!(hero.player.entity_state, EntityState::Run);
    assert!(hero.walks().await);
}

#[tokio::test]
async fn no_answer_calls_the_walk_off_without_calling_the_target_unreachable() {
    for reason in [NotReady::Failed, NotReady::Late, NotReady::Refused] {
        // Arrange
        let mut hero = Waiting::new().await;

        // Act
        hero.answered(Some(reason)).await;

        // Assert: free to ask again, and the target is still his.
        assert_eq!(hero.player.entity_state, EntityState::Stand);
        assert_eq!(hero.pending().await, None, "{reason:?}");
        let world = hero.world.lease().await;
        let runtime = &world.assistant_runtimes[&hero.player.name];
        assert!(runtime.target.is_some(), "{reason:?}");
    }
}

#[tokio::test]
async fn a_run_the_player_starts_meanwhile_is_not_overwritten() {
    // Arrange
    let mut hero = Waiting::new().await;
    hero.player.move_running = true;
    hero.player.entity_state = EntityState::Run;

    // Act
    hero.answered(None).await;

    // Assert
    assert!(!hero.walks().await);
    assert_eq!(hero.pending().await, None);
}

#[tokio::test]
async fn a_stopped_assistant_does_not_set_out() {
    // Arrange
    let mut hero = Waiting::new().await;
    {
        let mut world = hero.world.lease().await;
        let runtime = world.assistant_runtimes.get_mut(&hero.player.name);
        runtime.unwrap().revision += 1;
    }

    // Act
    hero.answered(None).await;

    // Assert
    assert_eq!(hero.player.entity_state, EntityState::Stand);
    assert!(!hero.walks().await);
}
