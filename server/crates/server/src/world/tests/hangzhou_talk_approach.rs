//! 杭州城 活动大使 (10139,10201) and 欧冶子 (9579,10951): a click from a
//! distance walks the source path and DoWithObject completes as soon as the
//! walker enters the 200x100 talk rectangle, usually between two waypoints.
//! The server validates the talk from its last accepted checkpoint, and source
//! DoStand carries no position, so the client must report that stop point as a
//! checkpoint first. These tests walk real source paths over the real obstacle
//! grid and check that the stop point is always an acceptable checkpoint from
//! the previous waypoint and a valid talk position, while the previous waypoint
//! alone is often still out of range (the recorded "距离过远" rejection).

use super::*;
use crate::movement::{self, SourceCheckpointDecision};
use crate::passability::SourceNpcOccupancy;
use std::path::Path;

const MAP: &str = "杭州城";
const AMBASSADOR: (u16, u16) = (10_139, 10_201);
const OUYEZI: (u16, u16) = (9_579, 10_951);

fn real_passability() -> &'static PassabilityMap {
    static MAPS: std::sync::OnceLock<PassabilityMap> = std::sync::OnceLock::new();
    MAPS.get_or_init(|| {
        PassabilityMap::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data"))
    })
}

fn talk_world(name: &str, at: (u16, u16)) -> (World, String) {
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        PassabilityMap::new(),
        MountCatalogue::default(),
    );
    let mut npc = instance(name, "npc-spawn/华东/杭州城/talk-approach");
    npc.entity_kind = EntityKind::FriendlyNpc;
    npc.interaction = EntityInteraction::Talk;
    npc.source_action = 0;
    npc.hp = 0;
    (npc.x, npc.y) = at;
    let id = npc.id.clone();
    let mut map = MapInstance::new(MAP.into());
    map.npcs.push(npc);
    world.maps.insert(MAP.into(), map);
    (world, id)
}

fn in_talk_range(at: (f32, f32), npc: (u16, u16)) -> bool {
    (at.0 - f32::from(npc.0)).abs() < f32::from(NPC_TALK_RANGE_X)
        && (at.1 - f32::from(npc.1)).abs() < f32::from(NPC_TALK_RANGE_Y)
}

/// Where the client's DoWithObject fires: the first point of the walked
/// polyline (rounded to the source coordinate it reports) inside the talk
/// rectangle, with the waypoint the server last accepted before it.
struct Stop {
    previous_waypoint: (u16, u16),
    stop: (u16, u16),
}

fn walk_until_in_range(start: (u16, u16), npc: (u16, u16)) -> Option<Stop> {
    let mut occupancy = SourceNpcOccupancy::default();
    occupancy.mark(npc.0, npc.1);
    let path = real_passability()
        .find_source_path_with_occupancy(MAP, start.0, start.1, npc.0, npc.1, false, &occupancy)?;
    let mut previous = start;
    for &waypoint in &path.waypoints {
        let (from, to) = (
            (f32::from(previous.0), f32::from(previous.1)),
            (f32::from(waypoint.0), f32::from(waypoint.1)),
        );
        let steps = (from.0 - to.0)
            .abs()
            .max((from.1 - to.1).abs())
            .ceil()
            .max(1.0) as u32;
        for step in 0..=steps {
            let t = step as f32 / steps as f32;
            let point = (
                (from.0 + (to.0 - from.0) * t).round(),
                (from.1 + (to.1 - from.1) * t).round(),
            );
            if in_talk_range(point, npc) {
                return Some(Stop {
                    previous_waypoint: previous,
                    stop: (point.0 as u16, point.1 as u16),
                });
            }
        }
        previous = waypoint;
    }
    None
}

/// Passable starts about 600 px away in the eight source directions.
fn distant_starts(npc: (u16, u16)) -> Vec<(u16, u16)> {
    let offsets = [
        (0, 400),
        (600, 300),
        (600, 0),
        (600, -300),
        (0, -400),
        (-600, -300),
        (-600, 0),
        (-600, 300),
    ];
    offsets
        .into_iter()
        .filter_map(|(dx, dy): (i32, i32)| {
            let x = u16::try_from(i32::from(npc.0) + dx).ok()?;
            let y = u16::try_from(i32::from(npc.1) + dy).ok()?;
            real_passability().nearest_passable_point(MAP, x, y, false)
        })
        .collect()
}

fn running_player_at(at: (u16, u16)) -> PlayerState {
    let mut player = PlayerState::default();
    player.location.map = MAP.into();
    (player.location.x, player.location.y) = at;
    player.actor.entity_state = EntityState::Run;
    player.motion.move_running = true;
    player.derived.speed = 5;
    player
}

fn assert_click_from_a_distance_talks(name: &str, npc: (u16, u16)) {
    let (world, id) = talk_world(name, npc);
    let starts = distant_starts(npc);
    assert!(
        starts.len() >= 6,
        "{name}: too few passable starts {starts:?}"
    );
    let mut lagging = 0;
    for start in starts {
        // Arrange
        let stop = walk_until_in_range(start, npc)
            .unwrap_or_else(|| panic!("{name}: no path from {start:?} enters talk range"));
        let player = running_player_at(stop.previous_waypoint);

        // Act
        let checkpoint = movement::source_checkpoint_decision(&player, stop.stop.0, stop.stop.1);
        let at_stop =
            world.validate_entity_target(MAP, stop.stop.0, stop.stop.1, &id, EntityIntent::Talk);
        let at_waypoint = world.validate_entity_target(
            MAP,
            stop.previous_waypoint.0,
            stop.previous_waypoint.1,
            &id,
            EntityIntent::Talk,
        );

        // Assert
        assert_eq!(
            checkpoint,
            SourceCheckpointDecision::Accepted,
            "{name} from {start:?}: stop {:?} after waypoint {:?}",
            stop.stop,
            stop.previous_waypoint
        );
        assert!(
            at_stop.is_ok(),
            "{name} from {start:?}: stop {:?} is not a talk position",
            stop.stop
        );
        lagging += usize::from(matches!(at_waypoint, Err(EntityTargetError::OutOfRange)));
    }
    assert!(
        lagging > 0,
        "{name}: every approach already had an in-range waypoint; the regression is untested"
    );
}

#[test]
fn hangzhou_second_ambassador_talks_from_the_stop_point_of_every_distant_click() {
    assert_click_from_a_distance_talks("活动大使", AMBASSADOR);
}

#[test]
fn hangzhou_ouyezi_talks_from_the_stop_point_of_every_distant_click() {
    assert_click_from_a_distance_talks("欧冶子", OUYEZI);
}

#[test]
fn tower_return_point_is_passable_and_inside_the_ambassadors_talk_range() {
    // Arrange
    let (world, id) = talk_world("活动大使", AMBASSADOR);
    let (x, y) = (crate::dungeon::RETURN_X, crate::dungeon::RETURN_Y);

    // Act
    let passable = real_passability().is_passable(MAP, x, y, false);
    let talk = world.validate_entity_target(MAP, x, y, &id, EntityIntent::Talk);

    // Assert
    assert!(passable, "return point ({x},{y}) is blocked");
    assert!(talk.is_ok(), "return point ({x},{y}) cannot talk: {talk:?}");
}
