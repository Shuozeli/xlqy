//! Starting, stopping and the server's replies (path, MoveResult).

use super::{NavCommand, NavFailure, NavPhase, Navigator, PendingAction};
use crate::navigation::{
    pending_action_in_range, plan_path_reply, source_path_interaction_approach, NavPoint,
    PathReplyContext, PathReplyPlan,
};
use crate::{MapCoord, PathResponse};

impl Navigator {
    /// Source DoRun / DoWithObject toward `destination`. A new destination
    /// supersedes the old Run (it ends at the predicted point first).
    pub fn travel(
        &mut self,
        label: &str,
        destination: NavPoint,
        pending: Option<PendingAction>,
    ) -> Vec<NavCommand> {
        let mut commands = Vec::new();
        self.label = label.to_owned();
        if !self.have_position || self.map.is_empty() {
            self.phase = NavPhase::Failed(NavFailure::NotPlaced);
            return commands;
        }
        if self.control.movement_locked() || self.control.in_flight() {
            self.phase = NavPhase::Failed(NavFailure::Controlled);
            return commands;
        }
        self.finish_run(&mut commands);
        self.clear_route();
        if let Some(action) = pending.as_ref() {
            if pending_action_in_range(&action.action, self.position, action.target) {
                commands.push(NavCommand::Interact {
                    action: action.action.clone(),
                    target_id: action.target_id.clone(),
                });
                self.pending = None;
                self.phase = NavPhase::Arrived;
                return commands;
            }
        }
        self.pending = pending;
        self.route_destination = Some(destination);
        if let Some(action) = self.pending.as_ref() {
            if let Some(approach) =
                source_path_interaction_approach(&action.action, self.position, destination)
            {
                // Already on the action boundary: step inside without a path.
                self.target = Some(approach);
                self.phase = NavPhase::Walking;
                return commands;
            }
        }
        self.request_path(destination, &mut commands);
        commands
    }

    pub(super) fn request_path(&mut self, destination: NavPoint, commands: &mut Vec<NavCommand>) {
        self.next_request_id = self.next_request_id.wrapping_add(1);
        self.awaiting_request = Some(self.next_request_id);
        self.path_waiting = true;
        self.phase = NavPhase::Planning;
        commands.push(NavCommand::RequestPath {
            request_id: self.next_request_id,
            map: self.map.clone(),
            start: Self::coordinates(self.position),
            end: Self::coordinates(destination),
        });
    }

    /// 停止: stand where the prediction is and forget the destination.
    pub fn stop(&mut self) -> Vec<NavCommand> {
        let mut commands = Vec::new();
        self.finish_run(&mut commands);
        self.clear_route();
        self.pending = None;
        if self.is_active() {
            self.phase = NavPhase::Stopped;
        }
        commands
    }

    /// A correlated path reply. `is_blocked` is the map's obstacle grid
    /// (always false when the client has no map resource).
    pub fn on_path_reply(
        &mut self,
        request_id: u64,
        reply: &PathResponse,
        cell_size: NavPoint,
        is_blocked: impl Fn(NavPoint) -> bool,
    ) -> Vec<NavCommand> {
        let mut commands = Vec::new();
        if self.awaiting_request != Some(request_id) {
            return commands;
        }
        self.awaiting_request = None;
        let pending = self
            .pending
            .as_ref()
            .map(|action| (action.action.as_str(), action.target));
        let context = PathReplyContext {
            position: self.position,
            route_destination: self.route_destination,
            pending,
            cell_size,
        };
        let plan = plan_path_reply(reply, &context, is_blocked);
        self.path_waiting = false;
        match plan {
            PathReplyPlan::Stale => {}
            PathReplyPlan::Follow { target, waypoints } => {
                self.target = Some(target);
                self.waypoints = waypoints;
                self.phase = NavPhase::Walking;
            }
            PathReplyPlan::Retry(point) => {
                self.route_destination = Some(point);
                self.request_path(point, &mut commands);
            }
            PathReplyPlan::ApplyPendingHere => {
                self.target = Some(self.position);
                self.phase = NavPhase::Walking;
            }
            PathReplyPlan::InteractHere => {
                // Source DoRun -> DoWithObject: stand where the Run stopped
                // (reported to the server first) and act from there.
                self.finish_run(&mut commands);
                if let Some(action) = self.pending.take() {
                    commands.push(NavCommand::Interact {
                        action: action.action,
                        target_id: action.target_id,
                    });
                }
                self.clear_route();
                self.phase = NavPhase::Arrived;
            }
            PathReplyPlan::GiveUp => {
                self.finish_run(&mut commands);
                self.clear_route();
                self.pending = None;
                self.phase = NavPhase::Failed(NavFailure::NoPath);
            }
        }
        commands
    }

    /// The server refused the path request (no path, rate limit, …): the
    /// same as an empty reply for the requested point.
    pub fn on_path_error(&mut self, request_id: u64) -> Vec<NavCommand> {
        let Some(destination) = self.route_destination else {
            return Vec::new();
        };
        let (x, y) = Self::coordinates(destination);
        let end = MapCoord {
            x: i32::from(x),
            y: i32::from(y),
        };
        let reply = PathResponse {
            request_end: end,
            effective_end: end,
            ..Default::default()
        };
        self.on_path_reply(request_id, &reply, (64.0, 32.0), |_| false)
    }

    /// Source RecvSpcPos: an accepted checkpoint confirms progress; a
    /// rejection invalidates the prediction (SetPos + DoStand).
    pub fn on_move_result(&mut self, x: u16, y: u16, accepted: bool) -> Vec<NavCommand> {
        let server = (f32::from(x), f32::from(y));
        self.last_server = server;
        let mut commands = Vec::new();
        if accepted {
            return commands;
        }
        let was_running = self.run_active;
        self.position = server;
        self.last_sent = server;
        self.have_position = true;
        if was_running {
            self.finish_run(&mut commands);
        }
        self.run_active = false;
        self.last_sent = server;
        self.clear_route();
        self.pending = None;
        if self.is_active() {
            // A portal trap also answers with a rejection before the map
            // change; the placement that follows reports the new map.
            self.phase = NavPhase::Failed(NavFailure::Rejected);
        }
        commands
    }
}
