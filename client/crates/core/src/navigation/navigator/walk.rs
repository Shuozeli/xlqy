//! Per-frame route following (source `KmNpc::OnRun`).

use super::{NavCommand, NavPhase, Navigator};
use crate::movement::source_checkpoint_interval_seconds;
use crate::navigation::{
    advance_route_frame, distance, pending_action_in_range, source_run_destination, NavFailure,
    RouteFrameInput,
};

impl Navigator {
    /// Advance the Run by `frame_seconds` at the server's `speed`.
    pub fn tick(&mut self, frame_seconds: f32, speed: u8) -> Vec<NavCommand> {
        let mut commands = Vec::new();
        // Source KmNpc::OnRun: DoStand as soon as 定身/眩晕 is active.
        if self.control.movement_locked() && (self.run_active || self.target.is_some()) {
            self.finish_run(&mut commands);
            self.clear_route();
            self.phase = NavPhase::Failed(NavFailure::Controlled);
            return commands;
        }
        let Some(target) = self.target else {
            if !(self.run_active && self.path_waiting) {
                self.finish_run(&mut commands);
            }
            return commands;
        };
        let to = (target.0 - self.position.0, target.1 - self.position.1);
        let length = distance(target, self.position);
        if length > 1.0 {
            self.facing = (to.0 / length, to.1 / length);
        }
        if self.complete_pending_in_range(&mut commands) {
            return commands;
        }
        if !self.run_active {
            let destination = source_run_destination(self.route_destination, target);
            let (x, y) = Self::coordinates(self.position);
            let (dest_x, dest_y) = Self::coordinates(destination);
            commands.push(NavCommand::Run {
                x,
                y,
                dest_x,
                dest_y,
                speed,
            });
            self.hold = Default::default();
            self.run_active = true;
            self.tick_carry = 0.0;
            self.checkpoint_elapsed = 0.0;
            self.last_sent = self.position;
        }
        let frame = advance_route_frame(RouteFrameInput {
            position: self.position,
            target,
            speed,
            tick_carry: self.tick_carry,
            frame_seconds,
            last_server: self.last_server,
        });
        self.position = frame.position;
        self.tick_carry = frame.tick_carry;
        if frame.held_ticks > 0 {
            let decision = self.hold.waiting(frame.held_ticks);
            self.hold = decision.next;
            if decision.retry {
                let destination = source_run_destination(self.route_destination, target);
                let (dest_x, dest_y) = Self::coordinates(destination);
                let (x, y) = Self::coordinates(self.position);
                commands.push(NavCommand::Run {
                    x,
                    y,
                    dest_x,
                    dest_y,
                    speed,
                });
                commands.push(NavCommand::Move { x, y });
                self.last_sent = (f32::from(x), f32::from(y));
                self.checkpoint_elapsed = 0.0;
            }
            return commands;
        }
        if frame.stepped {
            self.hold = Default::default();
        }
        if frame.reached {
            self.reach_waypoint(&mut commands);
        } else if frame.stepped {
            self.report_periodically(frame_seconds, speed, &mut commands);
        }
        commands
    }

    /// Fire a pending entity action as soon as it is within reach.
    fn complete_pending_in_range(&mut self, commands: &mut Vec<NavCommand>) -> bool {
        let Some(action) = self.pending.clone() else {
            return false;
        };
        let (x, y) = Self::coordinates(self.position);
        let reported = (f32::from(x), f32::from(y));
        if !pending_action_in_range(&action.action, reported, action.target) {
            return false;
        }
        self.finish_run(commands);
        commands.push(NavCommand::Interact {
            action: action.action,
            target_id: action.target_id,
        });
        self.pending = None;
        self.clear_route();
        self.phase = NavPhase::Arrived;
        true
    }

    /// The server validates an entity action from its last confirmed
    /// position and ignores DoStand's: every Stand (`finish_run`) reports a
    /// stop between waypoints first, an entity click that supersedes the
    /// Run included.
    pub(super) fn report_stop_point(&mut self, commands: &mut Vec<NavCommand>) {
        if self.run_active && distance(self.position, self.last_sent) > 0.5 {
            let (x, y) = Self::coordinates(self.position);
            commands.push(NavCommand::Move { x, y });
            self.last_sent = (f32::from(x), f32::from(y));
            self.position = self.last_sent;
        }
    }

    /// Source KmNpc::OnRun reports its position every
    /// `source_checkpoint_interval_seconds(speed)` while running, so each
    /// checkpoint stays inside the server's 128x64 step from the last one
    /// even on a long straight route segment.
    fn report_periodically(
        &mut self,
        frame_seconds: f32,
        speed: u8,
        commands: &mut Vec<NavCommand>,
    ) {
        self.checkpoint_elapsed += frame_seconds.max(0.0);
        let interval = source_checkpoint_interval_seconds(speed);
        if self.checkpoint_elapsed < interval {
            return;
        }
        self.checkpoint_elapsed %= interval;
        self.report_position(commands);
    }

    fn report_position(&mut self, commands: &mut Vec<NavCommand>) {
        if distance(self.position, self.last_sent) > 0.5 {
            let (x, y) = Self::coordinates(self.position);
            commands.push(NavCommand::Move { x, y });
            self.last_sent = (f32::from(x), f32::from(y));
        }
    }

    fn reach_waypoint(&mut self, commands: &mut Vec<NavCommand>) {
        // Every completed source waypoint is reported immediately.
        self.report_position(commands);
        self.checkpoint_elapsed = 0.0;
        if self.waypoints.is_empty() {
            self.target = None;
            self.finish_run(commands);
            if let Some(action) = self.pending.take() {
                if pending_action_in_range(&action.action, self.position, action.target) {
                    commands.push(NavCommand::Interact {
                        action: action.action,
                        target_id: action.target_id,
                    });
                }
            }
            self.route_destination = None;
            self.phase = NavPhase::Arrived;
            return;
        }
        let next = self.waypoints.remove(0);
        let segment = (next.0 - self.position.0, next.1 - self.position.1);
        let length = distance(next, self.position);
        if length > 1.0 {
            self.facing = (segment.0 / length, segment.1 / length);
        }
        self.target = Some(next);
    }
}
