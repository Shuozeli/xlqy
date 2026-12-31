use std::time::{Duration, Instant};

use super::super::tests as fixture;
use super::*;
use crate::dungeon::run_seats::SEAT_KEPT;
use crate::v3_rules::{pay_dungeon, TOWER};

const GOLD: u64 = 200_000;
const FEE: u64 = 50_000;
const NAME: &str = "甲";

fn server(number: u64) -> World {
    let mut world = fixture::world();
    world.returns_run_fees = Some(number);
    world
}

/// 甲 with a run it has just paid for; the instance.
fn opened(world: &mut World, now: Instant) -> String {
    drop(fixture::join(world, NAME, "杭州城"));
    let entry = fixture::enter(world, NAME, now);
    let player = world.online.get_mut(NAME).unwrap();
    player.gold = GOLD;
    let fee = pay_dungeon(player, TOWER);
    assert_eq!(fee, FEE);
    world.run_paid(&entry.key, NAME, fee);
    entry.key
}

/// 甲 as a save made now has it.
fn saved(world: &World) -> PlayerState {
    let mut revision = 1;
    let player = &world.online[NAME];
    world.rows_to_save("帐号", &mut revision, player).player
}

/// 甲 logs in with `save`; its money, and whether it was told.
fn login(world: &mut World, save: &PlayerState) -> (u64, bool) {
    let mut player = save.clone();
    let told = world.return_run_fee(&mut player).is_some();
    world.online.insert(NAME.into(), player.clone());
    (player.gold, told)
}

#[test]
fn a_run_that_the_restart_broke_off_is_paid_back_once() {
    // Arrange
    let mut last = server(1);
    opened(&mut last, Instant::now());
    let save = saved(&last);

    // Act
    let mut next = server(2);
    let first = login(&mut next, &save);
    let save = saved(&next);
    let again = login(&mut next, &save);
    let after_another = login(&mut server(3), &save);

    // Assert
    assert_eq!(first, (GOLD, true));
    assert_eq!((again, after_another), ((GOLD, false), (GOLD, false)));
}

#[test]
fn the_fee_waits_over_several_restarts_until_the_payer_is_back() {
    // Arrange
    let mut last = server(1);
    opened(&mut last, Instant::now());
    let mut next = server(2);
    next.online.insert(NAME.into(), saved(&last));

    // Act: saved again before it was given back.
    let save = saved(&next);

    // Assert
    assert_eq!(login(&mut server(3), &save), (GOLD, true));
}

#[test]
fn nothing_comes_back_as_long_as_the_server_runs() {
    // Arrange
    let mut world = server(1);
    opened(&mut world, Instant::now());
    let save = saved(&world);

    // Act
    let back = login(&mut world, &save);

    // Assert
    assert_eq!(back, (GOLD - FEE, false));
    assert!(
        saved(&world).unfinished_run.is_some(),
        "the run is still open"
    );
}

#[test]
fn a_lost_run_is_not_paid_back() {
    // Arrange
    let mut world = server(1);
    let now = Instant::now();
    opened(&mut world, now);
    world.v3.unsaved = Default::default();

    // Act: the time is up.
    crate::dungeon::tick(&mut world, now + Duration::from_secs(601));
    world.settle_run_fees();

    // Assert
    assert_eq!(saved(&world).unfinished_run, None);
    assert!(
        world.v3.unsaved.players.contains(NAME),
        "it is saved at once"
    );
}

#[test]
fn a_cleared_floor_leaves_the_run_open_and_the_top_ends_it() {
    // Arrange
    let mut world = server(1);
    let now = Instant::now();
    let key = opened(&mut world, now);
    let clear = |world: &mut World| {
        fixture::kill_boss(world, &key);
        crate::dungeon::tick(world, now + Duration::from_secs(1));
        world.settle_run_fees();
        saved(world).unfinished_run.is_some()
    };

    // Act
    let first = clear(&mut world);
    let run = world
        .dungeons
        .instances
        .get_mut(&key)
        .unwrap()
        .tower
        .as_mut();
    let run = run.unwrap();
    (run.floor, run.phase) = (4, TowerPhase::Fighting);
    let top = clear(&mut world);

    // Assert
    assert_eq!((first, top), (true, false));
}

/// 甲 goes as `leaves` says; the save it gets, and the server after it.
fn goes(world: &mut World, leaves: impl Fn(&mut World)) -> PlayerState {
    leaves(world);
    let save = saved(world);
    world.online.remove(NAME);
    save
}

fn by_himself(world: &mut World) {
    world.quitting.insert(NAME.into());
    world.run_payer_leaves(NAME);
}

/// A server that starts with the places that `last` has saved.
fn after(last: &World, number: u64) -> World {
    let mut next = server(number);
    next.bring_run_seats_back(last.dungeons.seats.saved().to_vec());
    next
}

#[test]
fn whoever_leaves_the_game_gives_the_fee_up_until_it_is_back() {
    // Arrange
    let mut world = server(1);
    opened(&mut world, Instant::now());

    // Act
    let away = goes(&mut world, by_himself);
    let after_a_restart = login(&mut after(&world, 2), &away);
    login(&mut world, &away);
    let back = saved(&world);

    // Assert
    assert_eq!(away.unfinished_run, None);
    assert_eq!(after_a_restart, (GOLD - FEE, false));
    assert!(back.unfinished_run.is_some());
}

#[test]
fn a_restart_while_the_place_of_a_lost_connection_is_kept_gives_the_fee_back_once() {
    // Arrange
    let mut last = server(1);
    opened(&mut last, Instant::now());
    let save = goes(&mut last, |world| world.run_payer_leaves(NAME));

    // Act
    let mut next = after(&last, 2);
    let back = login(&mut next, &save);
    let save = saved(&next);
    let again = login(&mut next, &save);
    let after_another = login(&mut after(&next, 3), &save);

    // Assert
    assert_eq!(save.unfinished_run, None);
    assert_eq!(back, (GOLD, true));
    assert_eq!((again, after_another), ((GOLD, false), (GOLD, false)));
}

#[test]
fn the_place_waits_over_several_restarts() {
    // Arrange
    let mut last = server(1);
    opened(&mut last, Instant::now());
    let save = goes(&mut last, |world| world.run_payer_leaves(NAME));

    // Act
    let mut second = after(&last, 2);
    second.settle_run_fees();
    let back = login(&mut after(&second, 3), &save);

    // Assert
    assert_eq!(back, (GOLD, true));
}

#[test]
fn a_lost_connection_gives_the_fee_up_once_the_place_is_gone() {
    // Arrange
    let clock = engine_clock::controlled_clock_at(1_000_000);
    clock.pause().unwrap();
    let mut world = server(1);
    world.set_simulation_clock(clock.clone());
    opened(&mut world, clock.now());
    let save = goes(&mut world, |world| world.run_payer_leaves(NAME));

    // Act
    clock.advance(SEAT_KEPT - Duration::from_millis(1)).unwrap();
    world.settle_run_fees();
    let before = login(&mut after(&world, 2), &save);
    clock.advance(Duration::from_millis(1)).unwrap();
    world.settle_run_fees();
    let later = login(&mut after(&world, 2), &save);

    // Assert
    assert_eq!(before, (GOLD, true));
    assert_eq!(later, (GOLD - FEE, false));
}

#[test]
fn whoever_comes_back_in_time_has_the_fee_in_the_own_save_again() {
    // Arrange
    let mut world = server(1);
    opened(&mut world, Instant::now());
    let save = goes(&mut world, |world| world.run_payer_leaves(NAME));
    world.v3.unsaved = Default::default();

    // Act
    let back = login(&mut world, &save);

    // Assert
    assert_eq!(back, (GOLD - FEE, false));
    assert!(world.v3.unsaved.players.contains(NAME));
    assert!(world.dungeons.seats.saved().is_empty());
    assert_eq!(login(&mut after(&world, 2), &saved(&world)), (GOLD, true));
}

#[test]
fn a_run_that_ends_without_the_lost_payer_owes_nothing() {
    // Arrange
    let mut world = server(1);
    let now = Instant::now();
    opened(&mut world, now);
    let save = goes(&mut world, |world| world.run_payer_leaves(NAME));

    // Act: the time is up.
    crate::dungeon::tick(&mut world, now + Duration::from_secs(601));
    world.settle_run_fees();

    // Assert
    assert_eq!(login(&mut after(&world, 2), &save), (GOLD - FEE, false));
}

#[test]
fn a_character_without_a_connection_is_paid_back_only_if_the_server_stops_first() {
    // Arrange
    let left = |restarting: bool| {
        let mut world = server(1);
        opened(&mut world, Instant::now());
        world.restarting = restarting;
        let save = goes(&mut world, |world| world.managed_run_payer_leaves(NAME));
        login(&mut after(&world, 2), &save)
    };

    // Act
    let (nobody_came, stopped) = (left(false), left(true));

    // Assert
    assert_eq!(nobody_came, (GOLD - FEE, false));
    assert_eq!(stopped, (GOLD, true));
}

#[test]
fn a_run_that_was_left_and_closed_is_not_paid_back() {
    // Arrange
    let mut world = server(1);
    let key = opened(&mut world, Instant::now());
    world.v3.unsaved = Default::default();

    // Act
    super::super::remove_instance(&mut world, &key);

    // Assert
    assert_eq!(saved(&world).unfinished_run, None);
    assert!(world.v3.unsaved.players.contains(NAME));
}

#[test]
fn an_offline_game_gives_nothing_back() {
    // Arrange
    let mut world = server(1);
    world.returns_run_fees = None;
    opened(&mut world, Instant::now());
    let save = saved(&world);
    let mut next = server(2);
    next.returns_run_fees = None;

    // Act
    let back = login(&mut next, &save);

    // Assert
    assert_eq!(save.unfinished_run, None);
    assert_eq!(back, (GOLD - FEE, false));
}
