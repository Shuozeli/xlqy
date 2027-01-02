use crate::navigation::NavPoint;
use crate::{source_coordinate, source_direction_from_vector, ControlClock};

/// A movement packet or interaction the client must send, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NavCommand {
    /// In-band `C2sPathRequest` for the current map.
    RequestPath {
        request_id: u64,
        map: String,
        start: (u16, u16),
        end: (u16, u16),
    },
    Run {
        x: u16,
        y: u16,
        dest_x: u16,
        dest_y: u16,
        speed: u8,
    },
    /// A reached waypoint (`NM_SPC_POS` checkpoint).
    Move {
        x: u16,
        y: u16,
    },
    Stand {
        x: u16,
        y: u16,
        direction: u8,
    },
    /// The pending entity action, now inside its source rectangle.
    Interact {
        action: String,
        target_id: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavFailure {
    /// The server found no path.
    NoPath,
    /// The server rejected a Run or checkpoint.
    Rejected,
    /// 定身/眩晕 (source `DoRun` refuses silently; the text client says so).
    Controlled,
    /// No position or map yet.
    NotPlaced,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NavPhase {
    #[default]
    Idle,
    /// Waiting for the path reply.
    Planning,
    Walking,
    Arrived,
    /// Arrived on another map through a portal.
    ChangedMap,
    Stopped,
    Failed(NavFailure),
}

/// An entity interaction completed on arrival (`talk` to an NPC, …).
#[derive(Clone, Debug, PartialEq)]
pub struct PendingAction {
    pub action: String,
    pub target_id: String,
    pub target: NavPoint,
}

#[derive(Clone, Debug, Default)]
pub struct Navigator {
    pub(super) map: String,
    pub(super) position: NavPoint,
    pub(super) have_position: bool,
    pub(super) last_server: NavPoint,
    pub(super) last_sent: NavPoint,
    pub(super) facing: NavPoint,
    pub(super) target: Option<NavPoint>,
    pub(super) waypoints: Vec<NavPoint>,
    pub(super) route_destination: Option<NavPoint>,
    pub(super) path_waiting: bool,
    pub(super) awaiting_request: Option<u64>,
    pub(super) next_request_id: u64,
    pub(super) pending: Option<PendingAction>,
    pub(super) run_active: bool,
    pub(super) tick_carry: f32,
    pub(super) hold: crate::navigation::route_frame::RunHold,
    /// Run time since the last reported position (source periodic NM_SPC_POS).
    pub(super) checkpoint_elapsed: f32,
    /// The world projection's last placement. Accepted checkpoints do not
    /// rewrite it, so an unchanged value is stale, not news.
    pub(super) observed: Option<NavPoint>,
    pub(super) label: String,
    pub(super) phase: NavPhase,
    pub(super) control: ControlClock,
}

impl Navigator {
    pub fn phase(&self) -> NavPhase {
        self.phase
    }

    /// The destination's display name (地图·NPC, portal, …).
    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn map(&self) -> &str {
        &self.map
    }

    pub fn position(&self) -> NavPoint {
        self.position
    }

    /// Planning or walking a route.
    pub fn is_active(&self) -> bool {
        matches!(self.phase, NavPhase::Planning | NavPhase::Walking)
    }

    /// Path requests waiting for a reply.
    pub fn awaiting_request(&self) -> Option<u64> {
        self.awaiting_request
    }

    /// Observe the owner's 定身/眩晕 countdown at `now` seconds.
    pub fn observe_control(&mut self, timers: crate::ControlTimers, now: f64) {
        self.control.observe(timers, now);
    }

    /// The authoritative placement from the world projection. Another map
    /// ends any route (a portal destination counts as arrival); on the same
    /// map the server position is adopted only while no Run is predicted.
    pub fn observe_placement(&mut self, map: &str, position: NavPoint) -> Vec<NavCommand> {
        if !self.have_position || self.map != map {
            // A portal trap answers the reached checkpoint with a rejection
            // and then moves the character: every map change after the
            // first placement ends the route on the new map.
            let placed_before = self.have_position;
            self.map = map.to_owned();
            self.observed = Some(position);
            self.place(position);
            self.clear_route();
            self.pending = None;
            if placed_before {
                self.phase = NavPhase::ChangedMap;
            }
            return Vec::new();
        }
        // Same map: adopt only a placement the server pushed since the last
        // observation (teleport, correction). The world keeps the last pushed
        // point while accepted checkpoints move on, so re-adopting it after a
        // walk would restart the next Run from where the previous one began.
        let pushed = self.observed != Some(position);
        self.observed = Some(position);
        if pushed && !self.run_active && !self.is_active() {
            self.place(position);
        }
        Vec::new()
    }

    /// Another local engine (the touch walker) moved and stood the hero:
    /// adopt its standing point, which the server confirmed, unless this
    /// navigator is itself routing.
    pub fn adopt_position(&mut self, position: NavPoint) {
        if self.have_position && !self.is_active() {
            self.place(position);
        }
    }

    /// The next frame is an explicit placement boundary (world baseline,
    /// EnterMap / teleport): adopt its position even when it equals the
    /// last observed one, which accepted checkpoints left behind.
    pub fn expect_placement(&mut self) {
        self.observed = None;
    }

    pub(super) fn place(&mut self, position: NavPoint) {
        self.position = position;
        self.last_server = position;
        self.last_sent = position;
        self.have_position = true;
        self.run_active = false;
        self.tick_carry = 0.0;
        self.checkpoint_elapsed = 0.0;
    }

    pub(super) fn clear_route(&mut self) {
        self.target = None;
        self.waypoints.clear();
        self.route_destination = None;
        self.path_waiting = false;
        self.awaiting_request = None;
    }

    pub(super) fn coordinates(point: NavPoint) -> (u16, u16) {
        (source_coordinate(point.0), source_coordinate(point.1))
    }

    /// Source DoStand (NM_SPC_STAND). The server keeps the last accepted
    /// checkpoint and ignores the Stand's x/y, and it drops a later Pos
    /// once the actor stands, so a Stand between waypoints is reported
    /// first (`report_stop_point`). Otherwise the standing prediction stays
    /// up to one cell ahead of the server for good.
    pub(super) fn finish_run(&mut self, commands: &mut Vec<NavCommand>) {
        if !self.run_active {
            return;
        }
        self.report_stop_point(commands);
        let (x, y) = Self::coordinates(self.position);
        // The graphical walker starts facing south (0, 1).
        let facing = if self.facing == (0.0, 0.0) {
            (0.0, 1.0)
        } else {
            self.facing
        };
        commands.push(NavCommand::Stand {
            x,
            y,
            direction: source_direction_from_vector(facing.0, facing.1),
        });
        self.run_active = false;
    }
}
