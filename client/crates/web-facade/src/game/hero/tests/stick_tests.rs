use xlqy_wire::proto::wrapper::xlqy3::proto as p;

use super::*;

#[test]
fn a_held_stick_runs_on_the_local_route_and_never_stands_between_aims() {
    // Arrange
    let mut client = hero_world(&combat(&[], &[]));
    client.on_map_digest(&grid_digest(80, 120, &[]));

    // Act: 3 s holding east, turning south-east halfway.
    let frames = hold(&mut client, 3_000, |ms| {
        if ms < 1_500 {
            (1.0, 0.0)
        } else {
            (0.7, 0.7)
        }
    });

    // Assert
    let kinds = kinds(&frames);
    let count = |kind| kinds.iter().filter(|k| **k == kind).count();
    assert_eq!(count(p::AnyC2s::C2sStand), 0, "{kinds:?}");
    assert_eq!(count(p::AnyC2s::C2sPathRequest), 0);
    assert!(count(p::AnyC2s::C2sRun) >= 2);
    let pos = client.game().hero().walker().pos;
    assert!(pos.x > 1_000.0 + 400.0 && pos.y > 1_000.0 + 40.0, "{pos}");
}

#[test]
fn a_stick_into_a_wall_walks_up_to_the_wall() {
    // Arrange: a wall column at x 1216..1280 (col 19).
    let wall: Vec<_> = (0..120).map(|row| (19, row)).collect();
    let mut client = hero_world(&combat(&[], &[]));
    client.on_map_digest(&grid_digest(80, 120, &wall));

    // Act
    hold(&mut client, 2_500, |_| (1.0, 0.0));

    // Assert: it reached the wall instead of standing still.
    let pos = client.game().hero().walker().pos;
    assert!(pos.x > 1_150.0 && pos.x < 1_216.0, "{pos}");
    assert!(client
        .game()
        .hero()
        .notices()
        .all(|n| n.reason != "no-path"));
}

#[test]
fn releasing_the_stick_stands_once_at_the_next_point() {
    // Arrange
    let mut client = hero_world(&combat(&[], &[]));
    client.on_map_digest(&grid_digest(80, 120, &[]));
    hold(&mut client, 1_000, |_| (1.0, 0.0));

    // Act
    client.stick_release();
    let frames = run(&mut client, 1_000, 1_000);

    // Assert
    let stands = kinds(&frames)
        .into_iter()
        .filter(|kind| *kind == p::AnyC2s::C2sStand)
        .count();
    assert_eq!(stands, 1);
    assert!(!client.game().hero().walker().run_active);
}

#[test]
fn stop_travel_stands_a_stick_run_and_hands_back_to_the_navigator() {
    // Arrange
    let mut client = hero_world(&combat(&[], &[]));
    client.on_map_digest(&grid_digest(80, 120, &[]));
    hold(&mut client, 800, |_| (1.0, 0.0));

    // Act
    client.dispatch(crate::WebUiEvent::Game(crate::GameEvent::StopTravel));
    let frames = drain(&mut client);

    // Assert
    assert_eq!(
        client.game().hero().owner(),
        crate::game::MotionOwner::Navigator
    );
    assert_eq!(kinds(&frames).last(), Some(&p::AnyC2s::C2sStand));
    let walker = client.game().hero().walker().pos;
    let navigator = client.game().navigator().position();
    assert_eq!((walker.x, walker.y), navigator);
}

/// An `S2cStateUpdate` with 定身 (`fixup_seconds`) on the hero.
fn rooted_update(seconds: i32) -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let msg = p::S2cStateUpdate::create(
        &mut b,
        &p::S2cStateUpdateArgs {
            life: 100,
            life_max: 100,
            fixup_seconds: seconds,
            ..Default::default()
        },
    );
    crate::testing::finish(b, p::AnyS2c::S2cStateUpdate, msg.as_union_value())
}

#[test]
fn a_rooted_hero_says_why_the_stick_does_not_move_it() {
    // Arrange
    let mut client = hero_world(&combat(&[], &[]));
    client.on_map_digest(&grid_digest(80, 120, &[]));
    client.on_message(&rooted_update(30));

    // Act: hold the stick for 1 s.
    let frames = hold(&mut client, 1_000, |_| (1.0, 0.0));

    // Assert: no Run, and one 定身/眩晕 notice for the whole hold.
    let kinds = kinds(&frames);
    assert!(!kinds.contains(&p::AnyC2s::C2sRun), "{kinds:?}");
    let locked: Vec<_> = client
        .game()
        .hero()
        .notices()
        .filter(|notice| notice.reason == "movement-locked")
        .collect();
    assert_eq!(locked.len(), 1);
}
