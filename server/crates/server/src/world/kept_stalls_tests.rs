use super::*;
use crate::session::player_for_disconnect_save;

const MINUTE: u64 = 60_000;

fn server(started_at_ms: u64) -> World {
    let mut world = crate::dungeon::tests::world();
    world.started_at_ms = Some(started_at_ms);
    world
}

fn now(world: &World) -> u64 {
    world.simulation_clock.unix_time_ms()
}

fn seller() -> PlayerState {
    PlayerState {
        name: "甲".into(),
        map: "杭州城".into(),
        level: 60,
        life: 100,
        on_sale: true,
        ..PlayerState::default()
    }
}

/// The save of the seller when the server stops, or when it just leaves.
fn save(stops: bool) -> PlayerState {
    let mut world = server(0);
    world.restarting = stops;
    player_for_disconnect_save(&world, &seller())
}

#[test]
fn a_stall_opens_again_at_the_first_login_after_a_restart_only() {
    // Arrange
    let mut world = server(0);
    world.started_at_ms = Some(now(&world));
    let mut player = save(true);
    let closed = !player.on_sale;

    // Act
    let first = world.open_stall_again(&mut player);
    let open = player.on_sale;
    let left = player_for_disconnect_save(&world, &player);
    let second = world.open_stall_again(&mut left.clone());

    // Assert
    assert_eq!((closed, first, open, second), (true, true, true, false));
    assert_eq!(left.stall_open_at_ms, None);
}

#[test]
fn it_stays_closed_for_whoever_comes_late_or_after_a_long_stop() {
    // Arrange: the server is up for 4 minutes; it was down for 6.
    let mut late = server(0);
    late.started_at_ms = Some(now(&late) - 4 * MINUTE);
    let mut long = server(0);
    long.started_at_ms = Some(now(&long));
    let mut old = save(true);
    old.stall_open_at_ms = Some(now(&long) - 6 * MINUTE);

    // Act
    let opened = [
        late.open_stall_again(&mut save(true)),
        long.open_stall_again(&mut old),
    ];

    // Assert
    assert_eq!(opened, [false, false]);
}

#[test]
fn a_seller_who_left_before_or_plays_offline_opens_it_again_alone() {
    // Arrange
    let mut world = server(0);
    world.started_at_ms = Some(now(&world));
    let mut offline = server(0);
    offline.started_at_ms = None;

    // Act
    let opened = [
        world.open_stall_again(&mut save(false)),
        offline.open_stall_again(&mut save(true)),
    ];

    // Assert
    assert_eq!(opened, [false, false]);
}
