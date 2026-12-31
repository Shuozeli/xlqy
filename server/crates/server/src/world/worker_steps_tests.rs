//! What happens between step one and step two: slow, failed, late, refused
//! and outdated answers. The routes of a companion on an open map.

use super::*;
use crate::world::companion_control::{test_scene, Order};
use crate::world::{tick_npc_movement_in, NpcInstance};
use std::time::Duration;
use xlqy3_shared::models::{EntityState, PlayerState};

const TARGET: (u16, u16) = (672, 80);

/// A pet that has been told to go to [`TARGET`]; no worker has answered.
fn ordered() -> (World, PlayerState) {
    let (mut world, player, _) = test_scene();
    world.online.insert(player.name.clone(), player.clone());
    world.hold_workers();
    actor(&mut world, "summon").hp = 0;
    order(&mut world, &player);
    (world, player)
}

fn order(world: &mut World, player: &PlayerState) {
    let order = Order::Move(TARGET.0, TARGET.1);
    world.control_companions(player, "test", order).unwrap();
}

fn pet(world: &World) -> &NpcInstance {
    world.maps["test"].find_npc("pet").unwrap()
}

fn actor<'a>(world: &'a mut World, id: &str) -> &'a mut NpcInstance {
    let map = world.maps.get_mut("test").unwrap();
    map.npcs.iter_mut().find(|npc| npc.id == id).unwrap()
}

fn has_route(world: &World) -> bool {
    world.maps["test"].npc_routes.contains_key("pet")
}

/// Frames of 40 ms, as the world tick runs them.
fn walk(
    world: &mut World,
    owner: &PlayerState,
    start: Instant,
    frames: std::ops::RangeInclusive<u64>,
) {
    let data = Arc::clone(&world.data);
    let owners = std::collections::HashSet::from([owner.name.clone()]);
    for frame in frames {
        world.maps.get_mut("test").unwrap().advance_npc_routes(
            start + Duration::from_millis(frame * 40),
            frame * 40,
            &data.passability,
            &owners,
        );
        world.ask_npc_routes();
    }
}

#[test]
fn an_actor_waits_where_it_is_while_its_route_is_planned() {
    // Arrange
    let (mut world, _) = ordered();
    let before = (pet(&world).x, pet(&world).y, pet(&world).state);

    // Act
    for _ in 0..5 {
        tick_npc_movement_in(&mut world);
        world.ask_npc_routes();
    }

    // Assert: it neither walks nor counts as unable to.
    assert_eq!(
        (pet(&world).x, pet(&world).y, pet(&world).state),
        before,
        "nothing happens before the answer"
    );
    assert_eq!(world.workers.open_count(), 1);
}

#[test]
fn the_answer_starts_the_walk() {
    // Arrange
    let (mut world, _) = ordered();

    // Act
    world.finish_held_jobs(None);

    // Assert
    assert_eq!(pet(&world).state, EntityState::Run);
    assert!(has_route(&world));
    assert_eq!(world.workers.open_count(), 0);
}

#[test]
fn an_answer_for_an_actor_that_died_changes_nothing() {
    // Arrange
    let (mut world, _) = ordered();
    actor(&mut world, "pet").hp = 0;
    actor(&mut world, "pet").state = EntityState::Dead;

    // Act
    world.finish_held_jobs(None);

    // Assert
    assert_eq!(pet(&world).state, EntityState::Dead);
    assert!(!has_route(&world));
}

#[test]
fn an_answer_for_another_place_is_not_used() {
    // Arrange: it was put far away while it waited.
    let (mut world, _) = ordered();
    let pet_now = actor(&mut world, "pet");
    (pet_now.x, pet_now.y) = (32, 976);

    // Act
    world.finish_held_jobs(None);

    // Assert: it has not jumped; the order is asked again from there.
    assert_eq!((pet(&world).x, pet(&world).y), (32, 976));
    assert!(!has_route(&world));
    world.ask_npc_routes();
    world.finish_held_jobs(None);
    assert!(has_route(&world));
}

#[test]
fn no_answer_is_not_no_way() {
    for reason in [NotReady::Failed, NotReady::Late, NotReady::Refused] {
        // Arrange
        let (mut world, _) = ordered();
        let before = (pet(&world).x, pet(&world).y, pet(&world).state);

        // Act
        world.finish_held_jobs(Some(reason));

        // Assert: it stays as it is, and the order is not forgotten.
        assert_eq!(
            (pet(&world).x, pet(&world).y, pet(&world).state),
            before,
            "{reason:?}"
        );
        world.ask_npc_routes();
        world.finish_held_jobs(None);
        assert!(has_route(&world), "{reason:?}");
    }
}

#[test]
fn an_order_that_never_gets_an_answer_is_given_up() {
    // Arrange
    let (mut world, _) = ordered();

    // Act
    for _ in 0..10 {
        world.finish_held_jobs(Some(NotReady::Refused));
        world.ask_npc_routes();
    }

    // Assert
    assert_eq!(world.workers.open_count(), 0);
}

#[test]
fn only_the_newest_question_counts() {
    // Arrange: a second order before the first was answered.
    let (mut world, player) = ordered();
    let second = Order::Move(160, 272);
    world.control_companions(&player, "test", second).unwrap();
    assert_eq!((world.held_jobs(), world.workers.open_count()), (2, 1));

    // Act: both are answered.
    world.finish_held_jobs(None);

    // Assert
    let plan = &world.maps["test"].npc_routes["pet"].plan;
    let to = plan.requested_destination.unwrap();
    assert_eq!((to.x, to.y), (160, 272));
}

#[test]
fn a_question_open_too_long_is_given_up() {
    // Arrange
    let (mut world, _) = ordered();
    world.workers.rules.give_up_after = Duration::ZERO;

    // Act
    world.give_up_late_workers();
    let after_giving_up = world.workers.open_count();
    world.finish_held_jobs(None);

    // Assert: the answer that comes after all is not used.
    assert_eq!(after_giving_up, 0);
    assert!(!has_route(&world));
}

#[test]
fn a_new_destination_that_is_not_planned_yet_does_not_stop_the_walk() {
    // Arrange: the pet walks east and is sent elsewhere on the way.
    let (mut world, player) = ordered();
    world.finish_held_jobs(None);
    let second = Order::Move(672, 272);
    world.control_companions(&player, "test", second).unwrap();
    let from = pet(&world).x;

    // Act: it passes several waypoints before a worker answers.
    let start = world.maps["test"].motion_clock;
    walk(&mut world, &player, start, 1..=40);
    let on_the_way = (pet(&world).x, pet(&world).y, pet(&world).state);
    world.finish_held_jobs(None);
    walk(&mut world, &player, start, 41..=80);

    // Assert: still on the old road, then on the new one.
    assert!(on_the_way.0 > from + 64, "{on_the_way:?}");
    assert_eq!((on_the_way.1, on_the_way.2), (80, EntityState::Run));
    assert!(pet(&world).y > 80);
}

#[tokio::test]
async fn real_threads_answer_the_world_without_being_waited_for() {
    // Arrange
    let (mut world, player, _) = test_scene();
    world.online.insert(player.name.clone(), player.clone());
    world.use_worker_threads(WorkerRules::default());
    let world = crate::world::share(world);
    let _answers = tokio::spawn(answer_loop(world.clone()));
    tokio::task::yield_now().await;

    // Act
    order(&mut *world.lease().await, &player);
    let asked = world.lease().await.workers.open_count();
    let answered = tokio::time::timeout(Duration::from_secs(10), wait_for_answers(&world)).await;

    // Assert
    assert!(asked > 0);
    assert!(answered.is_ok());
    assert!(has_route(&*world.lease().await));
}

#[test]
fn a_panicking_job_does_not_take_the_world_with_it() {
    // Arrange
    let (mut world, _, _) = test_scene();
    let asker = Asker::Walk("谁".into());

    // Act
    let result = world.ask_worker(asker, 0, || -> u8 { panic!("on purpose") }, |_, _| ());

    // Assert
    assert_eq!(
        result.err().map(|(result, _)| result),
        Some(Err(NotReady::Failed))
    );
}
