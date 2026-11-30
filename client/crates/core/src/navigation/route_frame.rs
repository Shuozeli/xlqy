//! One frame of local owner Run prediction in whole 40 ms source ticks.

use super::NavPoint;
use crate::{advance_source_ticks, SOURCE_TICK_MS};

/// How far the client may predict ahead of the last server-confirmed
/// position. If the server stops confirming moves (it rejects them into an
/// obstacle the local window did not know about), the walker pauses at this
/// leash instead of running away and later snapping back.
pub const MOVE_LEASH: f32 = 220.0;

/// A suspended tab may resume with a multi-second delta: carried time is
/// capped so one burst never covers more than a few ticks (one path cell).
const MAX_CARRIED_TICKS: f32 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RouteFrameInput {
    pub position: NavPoint,
    pub target: NavPoint,
    pub speed: u8,
    pub tick_carry: f32,
    pub frame_seconds: f32,
    pub last_server: NavPoint,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RouteFrame {
    pub position: NavPoint,
    pub tick_carry: f32,
    /// Seconds of source movement spent this frame (walk animation clock).
    pub movement_seconds: f32,
    /// The predicted step differs from the current position (even when the
    /// leash then holds the walker in place).
    pub stepped: bool,
    pub moving: bool,
    /// The current waypoint was reached (never while held at the leash).
    pub reached: bool,
}

/// Euclidean distance, computed like `glam::Vec2::distance`.
pub fn distance(a: NavPoint, b: NavPoint) -> f32 {
    let (dx, dy) = (a.0 - b.0, a.1 - b.1);
    (dx * dx + dy * dy).sqrt()
}

/// Source `KmNpc::OnRun`: advance toward `target` by the whole ticks the
/// accumulated frame time allows, holding at [`MOVE_LEASH`].
pub fn advance_route_frame(input: RouteFrameInput) -> RouteFrame {
    let tick_seconds = SOURCE_TICK_MS / 1_000.0;
    let frame_seconds = input.frame_seconds.max(0.0);
    let mut carry = (input.tick_carry + frame_seconds).min(tick_seconds * MAX_CARRIED_TICKS);
    let available_ticks = (carry / tick_seconds).floor() as u32;
    let tick_step =
        advance_source_ticks(input.position, input.target, input.speed, available_ticks);
    carry -= tick_step.ticks_used as f32 * tick_seconds;
    let step = tick_step.step;
    let next = (step.x, step.y);
    let stepped = next != input.position;
    let held = distance(next, input.last_server) > MOVE_LEASH;
    RouteFrame {
        position: if held { input.position } else { next },
        tick_carry: carry,
        movement_seconds: tick_step.ticks_used as f32 * tick_seconds,
        stepped,
        moving: !step.reached && !held,
        reached: step.reached && !held,
    }
}
