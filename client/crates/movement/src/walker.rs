//! The local hero's movement state: prediction, route, Run lifecycle and the
//! one-shot local action. Rendering state (camera, zoom) stays with each
//! client; everything the movement and cast rules read or write lives here.

use glam::Vec2;
use xlqy_core::jump::JumpFlight;

/// The owner's `NPC_JUMP` flight. `applied` is the position the jump last
/// wrote: anything else moving the walker (a rejected checkpoint, a teleport
/// or a resync) ends the flight where it was put.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LocalJump {
    pub flight: JumpFlight,
    pub tick_carry: f32,
    pub applied: Vec2,
}

/// A pending entity interaction: (action, argument, index), the same triple
/// the click dispatcher queues (`attack`/`talk`/`pickup`, target id).
pub type PendingInteraction = (String, String, u64);

/// Local authoritative player position (world coords) for smooth walking.
#[derive(Clone, Debug)]
pub struct Walker {
    pub pos: Vec2,
    pub have_pos: bool,
    /// Current source-path waypoint. Remaining waypoints are consumed without
    /// ending the Run between cells.
    pub target: Option<Vec2>,
    pub waypoints: Vec<Vec2>,
    pub route_destination: Option<Vec2>,
    /// Source DoRun received while an unowned local Run is active. Keep the
    /// current path until its next nonterminal waypoint, then request a path
    /// from that point to this latest raw destination.
    pub pending_source_destination: Option<Vec2>,
    /// `pending_source_destination` is the player's own click or held
    /// button, which also continues a Run from its last path point.
    pub retarget_at_end: bool,
    pub last_navigation_request: Option<Vec2>,
    /// FindPath queued this frame; `resolve_route` answers it before the
    /// walk step (locally, or by asking the server without a map grid).
    pub route_request: Option<crate::RouteRequest>,
    pub path_waiting: bool,
    pub pending: Option<PendingInteraction>,
    /// Original entity position for pending action validation. A blocked NPC
    /// may require a path request to a different, passable talk-range cell.
    pub pending_target: Option<Vec2>,
    /// Source `DoRun` found no path for the pending action, so `DoWithObject`
    /// completes it where the actor stands (see `PathReplyPlan::InteractHere`).
    pub pending_unrouted: bool,
    /// Latest accepted MoveResult checkpoint. Initial/resync snapshots can seed
    /// or correct it, but ordinary world observation must not move it backward.
    pub last_server: Vec2,
    pub last_map: String,
    pub applied_placement_revision: u64,
    pub facing: Vec2,
    pub moving: bool,
    pub anim: f32,
    /// transient one-shot action (cast/attack/rest) + render-clock deadline
    /// it should keep playing until; overrides walk/idle while active.
    pub act: String,
    pub act_started_at: f64,
    pub act_until: f64,
    /// last local position reported to the server (move-sync throttle)
    pub last_sent: Vec2,
    /// Source movement protocol lifecycle and cadence accumulator.
    pub run_active: bool,
    pub checkpoint_elapsed: f32,
    /// Unspent time toward the next whole 40 ms source game tick. One clock
    /// for the Run and the MoveMap camera, never reset by a Run, so the hero
    /// and the camera step in the same ticks.
    pub tick_carry: f32,
    /// Source ticks this display frame covers, and the hero's position after
    /// each tick it ran (a camera steps the same ticks toward them).
    pub frame_ticks: u32,
    pub tick_origin: Vec2,
    pub tick_positions: Vec<Vec2>,
    /// Previous whole-tick position used for smooth sub-tick visual
    /// interpolation on 60/120 Hz displays while preserving exact 40 ms ticks.
    pub prev_tick_pos: Vec2,
    /// True while interpolating the most recent local route tick from
    /// `prev_tick_pos` to `pos`, including through the final arrival tick.
    pub tick_interpolating: bool,
    /// Retry state only for the current uninterrupted confirmation stall.
    pub hold: xlqy_core::navigation::route_frame::RunHold,
    /// The path point of the leg being walked and its `GetDir`, taken where
    /// the leg starts and kept to its end like the source `m_Dir`.
    pub leg: Option<(Vec2, u8)>,
    /// The leg direction of the latest source tick, which is the tick
    /// `display_pos` draws; `None` draws `facing`.
    pub run_direction: Option<u8>,
    /// Server-authored assistant/script route. While present, local prediction
    /// and movement packets are disabled; the client samples this plan.
    pub server_motion: Option<xlqy_core::ActorMotionTrack>,
    /// Owner 定身/眩晕 countdown (`m_StateEffect`), observed each frame.
    pub control: xlqy_core::ControlClock,
    /// Alt+click jump in flight.
    pub jump: Option<LocalJump>,
    /// A route found no way at all (source FindPath failure: the walker
    /// stands). Hosts report it through `take_route_unreachable`.
    pub route_unreachable: bool,
    /// Host clock (ms) of the last reported unreachable route.
    pub unreachable_reported_ms: Option<u64>,
}

impl Default for Walker {
    fn default() -> Self {
        Self {
            pos: Vec2::ZERO,
            have_pos: false,
            target: None,
            waypoints: Vec::new(),
            route_destination: None,
            pending_source_destination: None,
            retarget_at_end: false,
            last_navigation_request: None,
            route_request: None,
            path_waiting: false,
            pending: None,
            pending_target: None,
            pending_unrouted: false,
            last_server: Vec2::ZERO,
            last_map: String::new(),
            applied_placement_revision: 0,
            facing: Vec2::new(0.0, 1.0),
            moving: false,
            anim: 0.0,
            act: String::new(),
            act_started_at: 0.0,
            act_until: 0.0,
            last_sent: Vec2::new(-1e9, -1e9),
            run_active: false,
            checkpoint_elapsed: 0.0,
            tick_carry: 0.0,
            frame_ticks: 0,
            tick_origin: Vec2::ZERO,
            tick_positions: Vec::new(),
            prev_tick_pos: Vec2::ZERO,
            tick_interpolating: false,
            hold: Default::default(),
            leg: None,
            run_direction: None,
            server_motion: None,
            control: xlqy_core::ControlClock::default(),
            jump: None,
            route_unreachable: false,
            unreachable_reported_ms: None,
        }
    }
}

impl Walker {
    /// A placement can interrupt a jump even at the last predicted point.
    /// Clear the input lock together with the flight and its animation.
    pub(crate) fn cancel_jump(&mut self) {
        if self.jump.take().is_some() || self.control.in_flight() {
            self.control.set_in_flight(false);
            self.act.clear();
            self.act_until = 0.0;
        }
    }

    /// Sub-tick visual position for 60/120 Hz rendering.
    ///
    /// Original C++ ran both `KmNpc::OnRun` and `Draw()` on a locked 40 ms
    /// (25 Hz) timer. On 60/120 Hz monitors, moving only on whole 40 ms ticks
    /// creates a 2-3-2-3 cadence judder (frozen frames followed by 8–14 px
    /// jumps). Keeping `pos` at exact 40 ms ticks preserves wire checkpoints,
    /// while interpolating between `prev_tick_pos` and `pos` by
    /// `tick_carry / 0.04` produces smooth continuous motion.
    pub fn display_pos(&self) -> Vec2 {
        if self.tick_interpolating && self.server_motion.is_none() && self.jump.is_none() {
            let delta = self.pos - self.prev_tick_pos;
            let d2 = delta.length_squared();
            if d2 > 0.01 && d2 <= 64.0 * 64.0 {
                let alpha =
                    (self.tick_carry / (xlqy_core::SOURCE_TICK_MS / 1_000.0)).clamp(0.0, 1.0);
                return self.prev_tick_pos.lerp(self.pos, alpha);
            }
        }
        self.pos
    }

    /// The direction to draw while running: the way the drawn step goes.
    /// The source moves only in its eight drawn directions (`KmNpc::OnRun`
    /// sets `m_Dir = GetDir(next point)` at every path point), so each leg is
    /// drawn, however short. `facing` already points along the next leg while
    /// the last tick of this one is still on screen.
    pub fn shown_run_direction(&self) -> Option<u8> {
        self.run_direction.filter(|_| self.moving)
    }

    /// On the last leg of a Run with no newer destination: without one it
    /// stands when this leg ends.
    pub fn run_is_ending(&self) -> bool {
        self.run_active
            && self.target.is_some()
            && self.waypoints.is_empty()
            && self.pending.is_none()
            && self.pending_source_destination.is_none()
    }

    /// `shown_run_direction`, or the facing while not running.
    pub fn shown_direction(&self) -> u8 {
        self.shown_run_direction()
            .unwrap_or_else(|| facing_direction(self.facing))
    }

    /// Source `m_Dir = GetDir(next point)`, once per leg.
    pub(crate) fn turn_to_leg(&mut self, target: Vec2) -> u8 {
        match self.leg {
            Some((point, direction)) if point == target => direction,
            _ => {
                let to = target - self.pos;
                let direction = xlqy_core::source_direction_from_vector(to.x, to.y);
                self.leg = Some((target, direction));
                direction
            }
        }
    }

    /// Drop the Run's direction when it ended; a server-owned route brings
    /// its own.
    pub(crate) fn settle_run_direction(&mut self) {
        if !self.moving {
            self.leg = None;
            self.run_direction = None;
        } else if self.server_motion.is_some() {
            self.leg = None;
            self.run_direction = Some(facing_direction(self.facing));
        }
    }

    /// The hero is in NPC_RUN (or about to be): a local Run, a route still
    /// being found, or a server-owned route.
    pub fn is_running(&self) -> bool {
        self.run_active
            || self.moving
            || self.target.is_some()
            || self.path_waiting
            || self.server_motion.is_some()
    }
}

/// Source eight-way direction codes as unit vectors.
pub fn source_direction_vector(direction: u8) -> Vec2 {
    match direction % 8 {
        0 => Vec2::new(0.0, 1.0),
        1 => Vec2::new(-1.0, 1.0).normalize(),
        2 => Vec2::new(-1.0, 0.0),
        3 => Vec2::new(-1.0, -1.0).normalize(),
        4 => Vec2::new(0.0, -1.0),
        5 => Vec2::new(1.0, -1.0).normalize(),
        6 => Vec2::new(1.0, 0.0),
        _ => Vec2::new(1.0, 1.0).normalize(),
    }
}

/// The source direction code of a facing vector.
pub fn facing_direction(facing: Vec2) -> u8 {
    xlqy_core::source_direction_from_vector(facing.x, facing.y)
}
