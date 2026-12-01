//! The cast swing: the server keeps the actor in its magic state for three
//! source frames after a cast and rejects a Run sent into it (移动被打断),
//! so a held stick or a tap runs only after `CAST_SWING_HOLD_MS`.

use xlqy_wire::proto::wrapper::xlqy3::proto as p;

use super::*;
use crate::game::{PressOutcome, CAST_SWING_HOLD_MS};
use crate::testing::accept_moves;
use crate::WebClient;

/// Hold the stick east from `start` for `ms` (stick + tick every 50 ms);
/// every sent frame with its page time.
fn hold_east_from(client: &mut WebClient, start: u64, ms: u64) -> Vec<(u64, p::AnyC2s)> {
    let mut sent = Vec::new();
    let mut now = start;
    while now < start + ms {
        client.stick(1.0, 0.0, now);
        now += 50;
        client.tick(now);
        let frames = drain(client);
        accept_moves(client, &frames);
        sent.extend(kinds(&frames).into_iter().map(|kind| (now, kind)));
    }
    sent
}

fn first_after(sent: &[(u64, p::AnyC2s)], kind: p::AnyC2s, after: u64) -> Option<u64> {
    sent.iter()
        .find(|(t, k)| *k == kind && *t >= after)
        .map(|(t, _)| *t)
}

#[test]
fn a_held_stick_runs_again_only_after_the_cast_swing() {
    // Arrange
    let mut client = hero_world(&combat(&[("m1", 1_300, 1_000)], &["s1"]));
    client.on_map_digest(&grid_digest(80, 120, &[]));
    hold(&mut client, 600, |_| (1.0, 0.0));
    let press = client.press_skill(0);
    drain(&mut client);

    // Act
    let sent = hold_east_from(&mut client, 600, 1_400);

    // Assert
    assert_eq!(press.outcome, PressOutcome::Queued);
    let cast = first_after(&sent, p::AnyC2s::C2sUseSkill, 0).expect("the cast");
    let run = first_after(&sent, p::AnyC2s::C2sRun, cast).expect("the hero runs again");
    assert!(
        run >= cast + CAST_SWING_HOLD_MS,
        "run at {run}, cast at {cast}"
    );
}

#[test]
fn a_tap_during_the_swing_walks_once_it_ends() {
    // Arrange
    let mut client = hero_world(&combat(&[("m1", 1_100, 1_000)], &["s1"]));
    client.on_map_digest(&grid_digest(80, 120, &[]));
    let press = client.press_skill(0);
    drain(&mut client);

    // Act
    client.tap_world(1_400.0, 1_000.0);
    let at_tap = kinds(&drain(&mut client));
    let later = kinds(&run(&mut client, 0, CAST_SWING_HOLD_MS + 100));

    // Assert
    assert_eq!(press.outcome, PressOutcome::Sent);
    assert!(!at_tap.contains(&p::AnyC2s::C2sRun), "{at_tap:?}");
    assert!(later.contains(&p::AnyC2s::C2sRun), "{later:?}");
}
