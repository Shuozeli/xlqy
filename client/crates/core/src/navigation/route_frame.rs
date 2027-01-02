//! One frame of local owner Run prediction in whole 40 ms source ticks.

use super::NavPoint;
use crate::{advance_source_ticks, SOURCE_TICK_MS};

/// How far the client may predict ahead of the last server-confirmed
/// position. If the server stops confirming moves (it rejects them into an
/// obstacle the local window did not know about), the walker pauses at this
/// leash instead of running away and later snapping back.
pub const MOVE_LEASH: f32 = 220.0;

/// A faster mount covers more ground during the same confirmation delay.
pub fn prediction_limit(speed: u8) -> f32 {
    const FOOT_SPEED: f32 = 4.0;
    MOVE_LEASH * (f32::from(speed) / FOOT_SPEED).max(1.0)
}

/// One second on the 40 ms simulation clock.
pub const LEASH_RETRY_TICKS: u32 = 25;

/// Each continuous stall gets one automatic retry. A new input can
/// request another, independently of the automatic timer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RunHold {
    ticks: u32,
    input_cooldown: u32,
    input_pending: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
pub struct RetryDecision {
    pub next: RunHold,
    pub retry: bool,
}

impl RunHold {
    pub fn ticks(self) -> u32 {
        self.ticks
    }

    pub fn waiting(self, elapsed: u32) -> RetryDecision {
        let ticks = self.ticks.saturating_add(elapsed);
        let automatic = self.ticks < LEASH_RETRY_TICKS && ticks >= LEASH_RETRY_TICKS;
        let cooldown = self.input_cooldown.saturating_sub(elapsed);
        let requested = self.input_pending && cooldown == 0;
        RetryDecision {
            next: Self {
                ticks,
                input_cooldown: if requested {
                    LEASH_RETRY_TICKS
                } else {
                    cooldown
                },
                input_pending: self.input_pending && !requested,
            },
            retry: automatic || requested,
        }
    }

    /// Before the automatic retry, the next Run will already carry the
    /// latest destination. Afterwards coalesce repeated input into one
    /// report, even if the player releases the pointer during cooldown.
    pub fn retarget(self) -> RetryDecision {
        let ready = self.ticks >= LEASH_RETRY_TICKS;
        let retry = ready && self.input_cooldown == 0;
        RetryDecision {
            next: Self {
                ticks: self.ticks,
                input_cooldown: if retry {
                    LEASH_RETRY_TICKS
                } else {
                    self.input_cooldown
                },
                input_pending: ready && !retry,
            },
            retry,
        }
    }
}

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
    /// Source ticks spent waiting for a position confirmation.
    pub held_ticks: u32,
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
/// accumulated frame time allows, holding at [`prediction_limit`].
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
    let held = distance(next, input.last_server) > prediction_limit(input.speed);
    RouteFrame {
        position: if held { input.position } else { next },
        tick_carry: carry,
        movement_seconds: tick_step.ticks_used as f32 * tick_seconds,
        stepped,
        held_ticks: if held { tick_step.ticks_used } else { 0 },
        moving: !step.reached && !held,
        reached: step.reached && !held,
    }
}
