use super::hops::{self, Hop};
use super::trip::*;
use super::{places, route};
use crate::navigation::{distance, NavPoint};

const SIZE: NavPoint = (28_160.0, 19_200.0);

fn scene<'a>(map: &'a str, pos: NavPoint, now_ms: u64) -> TripScene<'a> {
    TripScene {
        map,
        map_ready: true,
        pos,
        walking: false,
        mounted: false,
        has_mount: true,
        assistant_running: false,
        talking: false,
        life: 100,
        stamina: (1_000, 1_000),
        now_ms,
        map_size: SIZE,
        passable: &|_, _| true,
        person: &|_| None,
    }
}

/// Frames at one place until the trip is over or gives a step.
fn settle(trip: &mut Trip, map: &str, pos: NavPoint) -> (TripState, Vec<TripStep>) {
    let mut steps = Vec::new();
    for now_ms in (0..60_000).step_by(100) {
        let state = trip.step(&scene(map, pos, now_ms), &mut steps);
        if state != TripState::Going || !steps.is_empty() {
            return (state, steps);
        }
    }
    (TripState::Going, steps)
}

#[test]
fn the_route_goes_around_a_long_wall() {
    // Arrange: a wall with its only gap at the far end.
    let size = (12_800.0, 9_600.0);
    let passable = |at: NavPoint| !(6_400.0..6_464.0).contains(&at.0) || at.1 > 9_500.0;
    let (from, to) = ((1_000.0, 200.0), (12_000.0, 200.0));

    // Act
    let points = route::find(&passable, size, from, to).expect("route");

    // Assert
    assert_eq!(points.last(), Some(&to));
    assert!(points.iter().any(|point| point.1 > 9_000.0), "{points:?}");
    assert!(
        points
            .windows(2)
            .all(|pair| distance(pair[0], pair[1]) < 1_100.0),
        "{points:?}"
    );
}

#[test]
fn a_place_behind_a_closed_wall_has_no_route() {
    let passable = |at: NavPoint| !(6_400.0..6_464.0).contains(&at.0);
    assert_eq!(
        route::find(
            &passable,
            (12_800.0, 9_600.0),
            (200.0, 200.0),
            (12_000.0, 200.0)
        ),
        None
    );
}

#[test]
fn a_place_on_another_map_starts_with_the_way_to_the_portal() {
    // Arrange
    let portal = places::portal_graph()
        .plan("杭州城", "七星洞")
        .expect("route")[0]
        .point;
    let mut trip = Trip::new("七星洞", Some((900.0, 900.0)), None, "x");

    // Act
    let (state, steps) = settle(&mut trip, "杭州城", (100.0, 100.0));

    // Assert
    assert_eq!(state, TripState::Going);
    let [TripStep::Walk(point)] = steps[..] else {
        panic!("{steps:?}")
    };
    assert!(distance(point, portal) < distance((100.0, 100.0), portal));
}

#[test]
fn a_map_behind_a_ferry_leads_to_the_boatman_and_says_so() {
    // Arrange: only the boatman of 杭州城 goes to 桃花岛.
    let boat = places::next_ferry("杭州城", "桃花岛").expect("a boat");
    assert_eq!((boat.from_map, boat.to_map), ("杭州城", "桃花岛"));
    let at = places::npc_places(boat.provider)
        .into_iter()
        .find_map(|place| place.point.filter(|_| place.map == "杭州城"))
        .expect("the boatman stands somewhere");
    let far = (100.0, 100.0);

    // Act
    let walking = settle(&mut Trip::new("桃花岛", None, None, "x"), "杭州城", far);
    let there = settle(&mut Trip::new("桃花岛", None, None, "x"), "杭州城", at);

    // Assert: a walk, then a plain message; never a passage.
    assert!(matches!(walking.1[..], [TripStep::Walk(_)]), "{walking:?}");
    let TripState::Ended(why) = there.0 else {
        panic!("{there:?}")
    };
    assert!(
        why.contains("桃花岛") && why.contains(boat.provider),
        "{why}"
    );
    assert!(there.1.is_empty());
}

#[test]
fn a_map_nothing_leads_to_is_named_with_its_cell() {
    // Arrange
    let mut trip = Trip::new("没有的地图", Some((1_280.0, 640.0)), None, "x");

    // Act
    let (state, steps) = settle(&mut trip, "杭州城", (100.0, 100.0));

    // Assert
    let TripState::Ended(why) = state else {
        panic!("{state:?}")
    };
    assert!(why.contains("没有的地图[10,10]"), "{why}");
    assert!(steps.is_empty());
}

#[test]
fn somebody_behind_a_counter_is_reached_beside_it() {
    // Arrange: everything from the counter on is closed.
    let person = (2_000.0, 1_000.0);
    let counter = |at: NavPoint, _: bool| at.0 < 1_800.0;
    let mut trip = Trip::new("杭州城", Some(person), None, "x");
    let mut steps = Vec::new();
    let mut ask = |now_ms| {
        let mut scene = scene("杭州城", (1_750.0, 1_000.0), now_ms);
        scene.passable = &counter;
        trip.step(&scene, &mut steps)
    };

    // Act
    let states = [ask(0), ask(1_000), ask(4_000)];

    // Assert: it asks once, stands still, and that is as near as it gets.
    assert_eq!(
        states,
        [TripState::Going, TripState::Going, TripState::Arrived]
    );
    assert_eq!(steps.len(), 1);
}

#[test]
fn the_assistant_is_stopped_before_the_walk() {
    // Arrange
    let mut trip = Trip::new("杭州城", Some((9_000.0, 9_000.0)), None, "x");
    let mut running = scene("杭州城", (100.0, 100.0), 5_000);
    running.assistant_running = true;
    let mut steps = Vec::new();

    // Act
    trip.step(&running, &mut steps);

    // Assert
    assert_eq!(steps, [TripStep::StopAssistant]);
}

/// Two fences, each narrower than a jump, with a strip of grass between them.
fn two_fences(at: NavPoint, riding: bool) -> bool {
    let fence = |from: f32| (from..from + 256.0).contains(&at.0);
    riding || !(fence(6_400.0) || fence(6_784.0))
}

#[test]
fn nobody_without_a_mount_is_asked_to_ride() {
    // Arrange
    let mut trip = Trip::new("杭州城", Some((12_000.0, 1_008.0)), None, "x");
    let mut steps = Vec::new();

    // Act
    for now_ms in (0..2_000).step_by(100) {
        let mut scene = scene("杭州城", (6_300.0, 1_000.0), now_ms);
        scene.has_mount = false;
        scene.passable = &two_fences;
        trip.step(&scene, &mut steps);
    }

    // Assert: to the edge of the fence, for the jump.
    assert!(matches!(steps[..], [TripStep::Walk(_), ..]), "{steps:?}");
}

/// Where the game sets down whoever jumps to `to`.
fn landing(from: NavPoint, to: NavPoint) -> NavPoint {
    let whole = |(x, y): NavPoint| (x as i32, y as i32);
    let (x, y) = crate::jump::JumpFlight::new(whole(from), whole(to))
        .expect("a jump")
        .landing();
    let at = (x as f32, y as f32);
    assert!(two_fences(at, false), "{at:?} is on a fence");
    at
}

#[test]
fn a_jump_that_ends_elsewhere_is_planned_anew() {
    // Arrange: the first jump comes down at the far end of the open strip.
    let mut trip = Trip::new("杭州城", Some((12_000.0, 1_008.0)), None, "x");
    let (mut pos, mut jumps) = ((6_000.0, 1_000.0), 0);

    // Act
    let mut state = TripState::Going;
    for now_ms in (0..60_000).step_by(100) {
        let mut scene = scene("杭州城", pos, now_ms);
        scene.passable = &two_fences;
        scene.has_mount = false;
        let mut steps = Vec::new();
        state = trip.step(&scene, &mut steps);
        for step in &steps {
            match step {
                TripStep::Walk(to) => pos = *to,
                TripStep::Jump(to) => {
                    jumps += 1;
                    pos = landing(pos, *to);
                    if jumps == 1 {
                        pos.1 += 640.0;
                    }
                }
                other => panic!("{other:?}"),
            }
        }
        if state != TripState::Going {
            break;
        }
    }

    // Assert
    assert_eq!((state, jumps), (TripState::Arrived, 2));
}

#[test]
fn an_enclosure_is_left_by_the_fewest_jumps() {
    // Arrange
    let (from, to) = ((6_300.0, 1_000.0), (12_000.0, 1_000.0));

    // Act
    let out = hops::find(&two_fences, SIZE, (from, to), 1_000).expect("a way");
    let back = hops::find(&two_fences, SIZE, (to, from), 1_000).expect("a way");
    let wall = |at: NavPoint, _: bool| !(6_400.0..6_464.0).contains(&at.0);
    let weak = hops::find(&two_fences, SIZE, (from, to), 25);
    let walled = hops::find(&wall, SIZE, (from, to), 1_000);

    // Assert
    let across = |hops: &[Hop]| -> Vec<(i32, i32)> {
        hops.iter()
            .map(|hop| (hop.from.0 as i32, hop.land.0 as i32))
            .collect()
    };
    assert_eq!(across(&out), [(6_368, 6_683), (6_752, 7_067)]);
    assert_eq!(across(&back), [(7_072, 6_757), (6_688, 6_373)]);
    assert_eq!(walled, None, "nobody jumps over a wall");
    assert_eq!(weak, None, "300 units cost 30 体力");
}

#[test]
fn without_a_mount_the_trip_jumps_over_the_fence_and_walks_on() {
    // Arrange: every wish comes true at once, except the mount.
    let mut trip = Trip::new("杭州城", Some((12_000.0, 1_008.0)), None, "x");
    let mut pos = (6_000.0, 1_000.0);
    let mut asked = Vec::new();

    // Act
    let mut state = TripState::Going;
    for now_ms in (0..60_000).step_by(100) {
        let mut scene = scene("杭州城", pos, now_ms);
        scene.passable = &two_fences;
        let mut steps = Vec::new();
        state = trip.step(&scene, &mut steps);
        for step in &steps {
            match step {
                TripStep::Walk(to) => pos = *to,
                TripStep::Jump(to) => pos = landing(pos, *to),
                _ => {}
            }
        }
        asked.extend(steps);
        if state != TripState::Going {
            break;
        }
    }

    // Assert
    assert_eq!(state, TripState::Arrived, "{asked:?}");
    let count = |wanted: fn(&TripStep) -> bool| asked.iter().filter(|step| wanted(step)).count();
    assert_eq!(count(|step| matches!(step, TripStep::Mount)), 1);
    assert_eq!(count(|step| matches!(step, TripStep::Jump(_))), 2);
}

#[test]
fn a_tired_character_sits_until_it_can_jump() {
    rests_between_two_jumps(0);
}

#[test]
fn a_character_that_was_got_up_again_sits_down_once_more() {
    rests_between_two_jumps(1);
}

/// `lost`: so often sitting down has no effect.
fn rests_between_two_jumps(lost: usize) {
    // Arrange: one jump costs 36, 40 are the most this character has.
    let mut taken = 0;
    let mut trip = Trip::new("杭州城", Some((12_000.0, 1_008.0)), None, "x");
    let (mut pos, mut stamina, mut sits) = ((6_000.0, 1_000.0), 40.0, false);
    let mut asked = Vec::new();

    // Act
    let mut state = TripState::Going;
    for now_ms in (0..60_000).step_by(100) {
        let mut scene = scene("杭州城", pos, now_ms);
        scene.passable = &two_fences;
        scene.has_mount = false;
        scene.stamina = (stamina as i64, 40);
        let mut steps = Vec::new();
        state = trip.step(&scene, &mut steps);
        for step in &steps {
            match step {
                TripStep::Walk(to) => pos = *to,
                TripStep::Jump(to) => {
                    assert!(!sits && stamina >= 36.0, "{stamina}");
                    (pos, stamina) = (landing(pos, *to), stamina - 36.0);
                }
                TripStep::Rest => {
                    taken += 1;
                    sits = taken > lost;
                }
                TripStep::Stand => sits = false,
                other => panic!("{other:?}"),
            }
        }
        if sits {
            stamina += 0.1;
        }
        asked.extend(steps);
        if state != TripState::Going {
            break;
        }
    }

    // Assert
    assert_eq!(state, TripState::Arrived, "{asked:?}");
    assert_eq!(
        asked.iter().filter(|step| **step == TripStep::Rest).count(),
        1 + lost
    );
    assert_eq!(
        asked
            .iter()
            .filter(|step| matches!(step, TripStep::Jump(_)))
            .count(),
        2
    );
}

#[test]
fn a_jump_that_never_comes_off_ends_with_what_to_do() {
    // Arrange: 定身 or no stamina: the character walks, but never jumps.
    let mut trip = Trip::new(
        "杭州城",
        Some((12_000.0, 1_008.0)),
        None,
        "前往杭州城找韩闯",
    );
    let mut pos = (6_000.0, 1_000.0);
    let mut jumps = 0;

    // Act
    let mut state = TripState::Going;
    for now_ms in (0..60_000).step_by(100) {
        let mut scene = scene("杭州城", pos, now_ms);
        scene.passable = &two_fences;
        let mut steps = Vec::new();
        state = trip.step(&scene, &mut steps);
        for step in &steps {
            match step {
                TripStep::Walk(to) => pos = *to,
                TripStep::Jump(_) => jumps += 1,
                _ => {}
            }
        }
        if state != TripState::Going {
            break;
        }
    }

    // Assert
    let TripState::Ended(text) = &state else {
        panic!("{state:?}")
    };
    assert_eq!(
        text,
        "前往杭州城找韩闯：隔着矮栏，请等体力恢复后跳过去，或骑上坐骑"
    );
    assert_eq!(jumps, 3);
}

/// What a walk of a clicked link says after 1 s, 5 s and 9 s with these lives,
/// the assistant running or not, sitting for stamina or walking.
fn disturbed(lives: [i64; 3], assistant: [bool; 3], tired: bool) -> (TripState, Vec<TripStep>) {
    let mut trip = Trip::new("杭州城", Some((12_000.0, 1_008.0)), None, "x").careful();
    let mut steps = Vec::new();
    let mut state = TripState::Going;
    let mut pos = (6_000.0, 1_000.0);
    for now_ms in (0..12_000).step_by(100) {
        let at = usize::try_from(now_ms / 4_000).unwrap();
        let mut scene = scene("杭州城", pos, now_ms);
        (scene.life, scene.assistant_running) = (lives[at], assistant[at]);
        scene.has_mount = false;
        scene.passable = &two_fences;
        scene.stamina = (if tired { 1 } else { 100 }, 100);
        let mut asked = Vec::new();
        state = trip.step(&scene, &mut asked);
        if let Some(TripStep::Walk(to)) = asked.last() {
            pos = *to;
        }
        steps.extend(asked);
        if state != TripState::Going {
            break;
        }
    }
    (state, steps)
}

#[test]
fn a_blow_ends_the_walk_and_gets_the_character_up() {
    // Act
    let (healed, _) = disturbed([90, 95, 100], [false; 3], true);
    let (hit, steps) = disturbed([90, 90, 80], [false; 3], true);

    // Assert
    assert_eq!(healed, TripState::Going);
    assert_eq!(hit, TripState::Ended("x：受到攻击，停下了".into()));
    assert_eq!(steps[steps.len() - 2..], [TripStep::Rest, TripStep::Stand]);
}

#[test]
fn an_assistant_started_on_the_way_is_not_switched_off_again() {
    // Act
    let (before, steps) = disturbed([90; 3], [true, false, false], false);
    let (later, _) = disturbed([90; 3], [false, true, true], false);

    // Assert
    assert_eq!(before, TripState::Going);
    assert_eq!(steps[0], TripStep::StopAssistant);
    assert_eq!(
        later,
        TripState::Ended("x：仙侣助手开始了，不再走了".into())
    );
}

#[test]
fn a_walk_that_gets_nowhere_gives_up_with_a_word() {
    // Arrange: 仙侣助手 that never stops.
    let mut trip = Trip::new("杭州城", Some((12_000.0, 1_008.0)), None, "x").careful();
    let mut state = TripState::Going;

    // Act
    for now_ms in (0..200_000).step_by(1_000) {
        let mut scene = scene("杭州城", (6_000.0, 1_000.0), now_ms);
        scene.assistant_running = true;
        state = trip.step(&scene, &mut Vec::new());
        if state != TripState::Going {
            break;
        }
    }

    // Assert
    assert_eq!(
        state,
        TripState::Ended("x：路走不通，请自己走一段再点一次".into())
    );
}

#[test]
fn a_character_that_gains_no_stamina_is_told_what_to_do() {
    // Arrange: slowed, in a fight, or whatever else keeps 体力 down.
    let mut trip = Trip::new("杭州城", Some((12_000.0, 1_008.0)), None, "x");
    let (mut pos, mut asked) = ((6_000.0, 1_000.0), Vec::new());

    // Act
    let mut state = TripState::Going;
    let mut ended_ms = 0;
    for now_ms in (0..200_000).step_by(100) {
        let mut scene = scene("杭州城", pos, now_ms);
        scene.passable = &two_fences;
        scene.has_mount = false;
        scene.stamina = (3, 40);
        let mut steps = Vec::new();
        state = trip.step(&scene, &mut steps);
        if let Some(TripStep::Walk(to)) = steps.last() {
            pos = *to;
        }
        asked.extend(steps);
        if state != TripState::Going {
            ended_ms = now_ms;
            break;
        }
    }

    // Assert
    assert_eq!(
        state,
        TripState::Ended("x：体力不够，恢复后再点一次".into())
    );
    assert!(ended_ms < 30_000, "{ended_ms}");
    let sits = asked.iter().filter(|step| **step == TripStep::Rest).count();
    assert_eq!((sits, asked.last()), (3, Some(&TripStep::Stand)));
}

#[test]
fn automatic_jumps_can_leave_an_isolated_cell_but_never_aim_to_land_on_it() {
    // A single dry tile in a low obstacle and a walkable bank to its right.
    let grid = |(x, y): NavPoint, mounted: bool| {
        mounted || ((x / 64.0) as i32, (y / 32.0) as i32) == (2, 2) || x >= 320.0
    };
    let island = (160.0, 80.0);
    let bank = (416.0, 80.0);
    let path = |from, to| hops::find(&grid, (640.0, 160.0), (from, to), 100);
    assert_eq!(path(island, bank).unwrap().len(), 1);
    assert!(path(bank, island).is_none());
}
