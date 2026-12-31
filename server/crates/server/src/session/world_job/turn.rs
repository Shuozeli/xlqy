//! A session's turn: one handler, from its start to its end.
//!
//! The game thread does one piece of work at a time, and a turn is one: a
//! handler never waits, so nobody else changes the character or the world
//! between its first step and its last. That is why no character is ever
//! held for a handler. Work that has to wait (storage, a log page) happens
//! outside a turn, or answers in a later one ([`World::ask_storage`]).

use std::future::Future;
use std::task::Poll;
use std::time::Instant;

use xlqy3_shared::models::PlayerState;

use crate::world::{
    LongestTurn, MapSubscription, SessionView, SessionVisibility, SharedWorld, World,
};

/// The change of its character ([`World::online`]) that a session copied last.
#[derive(Debug, Default)]
pub(crate) struct Seen(Option<u64>);

/// Run a turn. A turn that waits is a bug: other players' work would run in
/// its middle. Tests stop there; the live server reports it and goes on.
pub(crate) async fn in_one_go<F: Future>(what: &'static str, turn: F) -> F::Output {
    let mut turn = std::pin::pin!(turn);
    let started = Instant::now();
    let first = std::future::poll_fn(|context| Poll::Ready(turn.as_mut().poll(context))).await;
    LongestTurn::note(what, started.elapsed());
    match first {
        Poll::Ready(output) => output,
        Poll::Pending => {
            if cfg!(any(test, feature = "test-world-harness")) {
                panic!("{what} waited in the middle of its turn");
            }
            tracing::error!(what, "a game handler waited in the middle of its turn");
            turn.await
        }
    }
}

/// Start a turn: the owner's cached character and revision follow the
/// world's, and the resting view comes back to the session.
pub(crate) fn begin(
    world: &SharedWorld,
    player: &mut PlayerState,
    seen: &mut Seen,
    revision: &mut i64,
    visibility: &mut SessionVisibility,
    subscription: &mut Option<MapSubscription>,
) {
    let mut world = world.open();
    world.begin_turn();
    refresh_in(&mut world, player, seen, revision);
    if let Some(view) = world.take_session_view(&player.name) {
        *visibility = view.visibility;
        *subscription = view.subscription;
    }
}

/// End a turn: the view rests in the world, which learns the owner's
/// revision.
pub(crate) fn end(
    world: &SharedWorld,
    player: &PlayerState,
    revision: &mut i64,
    visibility: &mut SessionVisibility,
    subscription: &mut Option<MapSubscription>,
) {
    let view = SessionView::rest(player, visibility, subscription);
    let mut world = world.open();
    world.rest_session_view(&player.name, view);
    sync_revision_in(&mut world, &player.name, revision);
    world.end_turn();
    sync_revision_in(&mut world, &player.name, revision);
}

/// Take the world's copy of the owner's character and bring the revisions
/// into step: another player may have changed it since the owner's last turn.
pub(crate) fn refresh(
    world: &SharedWorld,
    player: &mut PlayerState,
    seen: &mut Seen,
    revision: &mut i64,
) {
    refresh_in(&mut world.open(), player, seen, revision);
}

fn refresh_in(world: &mut World, player: &mut PlayerState, seen: &mut Seen, revision: &mut i64) {
    let change = world.online.change(&player.name);
    if change.is_some() && change != seen.0 {
        *player = world.online[&player.name].clone();
        seen.0 = change;
    }
    sync_revision_in(world, &player.name, revision);
}

/// Bring `name`'s revision and the world's into step: both become the
/// newer (revisions only grow). Only an online character has one.
fn sync_revision_in(world: &mut World, name: &str, revision: &mut i64) {
    if !world.online.contains_key(name) {
        return;
    }
    let known = world
        .storage_revisions
        .entry(name.to_owned())
        .or_insert(*revision);
    let newest = (*known).max(*revision);
    *known = newest;
    *revision = newest;
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[tokio::test]
    async fn a_turn_that_never_waits_gives_its_result() {
        // Act
        let result = in_one_go("a test", async {
            std::future::ready(()).await;
            7
        })
        .await;

        // Assert
        assert_eq!(result, 7);
    }

    #[tokio::test]
    async fn the_longest_turn_keeps_its_name_until_it_is_taken() {
        // Arrange
        LongestTurn::take();
        in_one_go("a short turn", async {}).await;
        in_one_go("a long turn", async {
            std::thread::sleep(Duration::from_millis(5));
        })
        .await;
        in_one_go("another short turn", async {}).await;

        // Act
        let longest = LongestTurn::take();

        // Assert
        assert_eq!(longest.what, "a long turn");
        assert!(longest.took >= Duration::from_millis(5));
        assert_eq!(LongestTurn::take(), LongestTurn::default());
    }

    #[tokio::test]
    #[should_panic(expected = "a test waited in the middle of its turn")]
    async fn a_turn_that_waits_is_refused() {
        // Act
        in_one_go("a test", tokio::task::yield_now()).await;
    }
}
