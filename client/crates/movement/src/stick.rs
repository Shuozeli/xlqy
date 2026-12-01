//! A virtual stick as source `DoRun` destinations.
//!
//! A held stick aims along its direction at the farthest walkable point of
//! the ray (from the static obstacle grid), so a wall ahead stops the hero
//! at the wall instead of failing the path. Re-aims retarget the live Run
//! (`request_walk_path` while in NPC_RUN sends a new Run and keeps the
//! path), so no Stand ever separates two aims.

use glam::Vec2;
use xlqy_core::navigation::source_path::SourceObstacleGrid;

/// How far ahead of the hero a stick aims (world px along the ray).
pub const STICK_REACH: f32 = 320.0;
/// Re-aim interval while the direction holds: the source held-button
/// `DoRun` repeat (`OnTimerEvent` every 12 ticks of 40 ms).
pub const STICK_RETARGET_MS: u64 = 480;
/// No two aims closer together than this (touch jitter).
pub const STICK_MIN_REAIM_MS: u64 = 100;
/// A smaller stick deflection is the centre (no movement).
pub const STICK_DEADZONE: f32 = 0.2;
/// Re-aim at once when the direction turns more than this (cos 20°).
pub const STICK_TURN_COS: f32 = 0.94;
/// Re-aim when the hero is this close to the aimed point.
pub const STICK_NEAR_END: f32 = 128.0;

/// The last aim of a held stick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StickAim {
    pub direction: Vec2,
    pub destination: Vec2,
    pub aimed_ms: u64,
}

/// The farthest walkable point along `direction` from `from` within
/// `reach`, sliding along a wall when straight ahead is blocked at once.
/// `None` when no direction near the stick moves the hero.
pub fn stick_destination(
    grid: &SourceObstacleGrid,
    from: Vec2,
    direction: Vec2,
    reach: f32,
    mounted: bool,
) -> Option<Vec2> {
    let direction = direction.try_normalize()?;
    let straight = clear_run(grid, from, direction, reach, mounted);
    if straight.distance(from) >= SLIDE_BELOW {
        return Some(straight);
    }
    // Blocked at once: slide along the wall in the nearest open direction,
    // preferring small deflections (the stick's side first).
    let side = if direction.perp_dot(Vec2::Y) >= 0.0 {
        1.0
    } else {
        -1.0
    };
    SLIDE_DEGREES
        .iter()
        .flat_map(|degrees| [side * degrees, -side * degrees])
        .map(|degrees: f32| Vec2::from_angle(degrees.to_radians()).rotate(direction))
        .map(|turned| clear_run(grid, from, turned, reach, mounted))
        .find(|end| end.distance(from) >= SLIDE_BELOW)
}

/// A straight-ahead run shorter than this counts as blocked.
const SLIDE_BELOW: f32 = 32.0;
/// Deflections tried when straight ahead is blocked: a diagonal push into a
/// wall slides along it; a push straight into it (every ray within 60° hits
/// the wall at once) stays put.
const SLIDE_DEGREES: [f32; 2] = [30.0, 60.0];
/// Ray sample spacing: under half a 32 px cell row.
const RAY_STEP: f32 = 12.0;

/// The last passable sample along `direction` before the first blocked one.
fn clear_run(
    grid: &SourceObstacleGrid,
    from: Vec2,
    direction: Vec2,
    reach: f32,
    mounted: bool,
) -> Vec2 {
    let passable = |point: Vec2| {
        point.x >= 0.0
            && point.y >= 0.0
            && point.x <= f32::from(u16::MAX)
            && point.y <= f32::from(u16::MAX)
            && grid.is_passable(point.x as u16, point.y as u16, mounted)
    };
    let mut last = from;
    let mut travelled = RAY_STEP;
    while travelled <= reach + 0.5 {
        let point = from + direction * travelled.min(reach);
        if !passable(point) {
            break;
        }
        last = point;
        travelled += RAY_STEP;
    }
    if travelled > reach && passable(from + direction * reach) {
        last = from + direction * reach;
    }
    last
}

/// Whether a held stick pointing along `direction` at `now_ms` aims again.
pub fn should_reaim(previous: Option<&StickAim>, direction: Vec2, hero: Vec2, now_ms: u64) -> bool {
    let Some(previous) = previous else {
        return true;
    };
    let elapsed = now_ms.saturating_sub(previous.aimed_ms);
    if elapsed < STICK_MIN_REAIM_MS {
        return false;
    }
    let turned = previous.direction.dot(direction.normalize_or_zero()) < STICK_TURN_COS;
    turned || hero.distance(previous.destination) <= STICK_NEAR_END || elapsed >= STICK_RETARGET_MS
}
