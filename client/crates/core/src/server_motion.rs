//! Server-authored motion-plan presentation.
//!
//! The server owns the route and authoritative actor state.  The client owns
//! only continuous sampling of that immutable route on its render clock.

use crate::{advance_source_waypoint, RemoteMotionPoint};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotionPlanSource {
    Manual,
    Assistant,
    Scripted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotionStopReason {
    Arrived,
    ManualOverride,
    Replanned,
    Blocked,
    ActorStateChanged,
    MapChanged,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActorMotionPlan {
    pub movement_id: u64,
    pub actor_id: String,
    pub map_id: String,
    pub server_started_at_ms: u64,
    pub from_x: u16,
    pub from_y: u16,
    pub waypoints: Vec<(u16, u16)>,
    pub speed: u16,
    pub direction: u8,
    pub mounted: bool,
    pub source: MotionPlanSource,
    pub run_id: u64,
    pub assistant_runtime_revision: u64,
    /// Original DoRun request, distinct from the final path waypoint.
    pub requested_destination: Option<(u16, u16)>,
}

/// Repeated source DoRun packet. The active route and movement ID stay intact;
/// an accepted speed change starts a new interpolation segment at the current
/// presented position, as source MPC Run reads its live speed each frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActorRunReaffirmed {
    pub movement_id: u64,
    pub reaffirm_seq: u64,
    pub actor_id: String,
    pub map_id: String,
    pub server_time_ms: u64,
    pub x: u16,
    pub y: u16,
    pub dest_x: u16,
    pub dest_y: u16,
    pub speed: u16,
    pub run_id: u64,
    pub assistant_runtime_revision: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActorMotionStopped {
    pub movement_id: u64,
    pub actor_id: String,
    pub map_id: String,
    pub server_time_ms: u64,
    pub x: u16,
    pub y: u16,
    pub direction: u8,
    pub reason: MotionStopReason,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActorMotionEvent {
    Reset,
    Plan(ActorMotionPlan),
    Reaffirmed(ActorRunReaffirmed),
    Stopped(ActorMotionStopped),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ActorMotionSample {
    pub position: RemoteMotionPoint,
    pub direction: u8,
    pub moving: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ActorMotionTrack {
    plan: ActorMotionPlan,
    segment: MotionSegment,
    last_reaffirm_seq: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct MotionSegment {
    from: RemoteMotionPoint,
    local_started_at_ms: u64,
    waypoint_index: usize,
    speed: u8,
    direction: u8,
}

impl ActorMotionTrack {
    pub fn new(plan: ActorMotionPlan, local_started_at_ms: u64) -> Option<Self> {
        (!plan.actor_id.is_empty()
            && !plan.map_id.is_empty()
            && plan.speed > 0
            && !plan.waypoints.is_empty())
        .then_some(Self {
            segment: MotionSegment {
                from: RemoteMotionPoint {
                    x: f32::from(plan.from_x),
                    y: f32::from(plan.from_y),
                },
                local_started_at_ms,
                waypoint_index: 0,
                speed: plan.speed.min(u16::from(u8::MAX)) as u8,
                direction: plan.direction % 8,
            },
            plan,
            last_reaffirm_seq: 0,
        })
    }

    pub fn movement_id(&self) -> u64 {
        self.plan.movement_id
    }

    pub fn actor_id(&self) -> &str {
        &self.plan.actor_id
    }

    pub fn map_id(&self) -> &str {
        &self.plan.map_id
    }

    pub fn source(&self) -> MotionPlanSource {
        self.plan.source
    }

    pub fn run_id(&self) -> u64 {
        self.plan.run_id
    }

    pub(crate) fn requested_destination(&self) -> (u16, u16) {
        self.plan
            .requested_destination
            .unwrap_or_else(|| *self.plan.waypoints.last().expect("validated motion plan"))
    }

    /// Identify the next waypoint where source OnRun can re-path. The final
    /// point terminates NPC_RUN before changed-destination handling.
    pub(crate) fn next_nonterminal_waypoint(&self, now_ms: u64) -> Option<(usize, (u16, u16))> {
        let (_, index) = self.sample_cursor(now_ms);
        (index + 1 < self.plan.waypoints.len()).then(|| (index, self.plan.waypoints[index]))
    }

    pub(crate) fn reached_waypoint(&self, index: usize, now_ms: u64) -> bool {
        self.sample_cursor(now_ms).1 > index
    }

    /// A raw source Run changes the actor's speed without replacing its path.
    pub(crate) fn apply_source_run_speed(&mut self, speed: u8, now_ms: u64) {
        if speed == self.segment.speed {
            return;
        }
        // A plan may be stamped slightly ahead of the current local timeline.
        let anchor_now = now_ms.max(self.segment.local_started_at_ms);
        let (sample, waypoint_index) = self.sample_cursor(anchor_now);
        self.segment = MotionSegment {
            from: sample.position,
            local_started_at_ms: anchor_now,
            waypoint_index,
            speed,
            direction: sample.direction,
        };
    }

    pub fn sample(&self, now_ms: u64) -> ActorMotionSample {
        self.sample_cursor(now_ms).0
    }

    /// Apply one accepted source Run packet to this active interpolation track.
    /// A speed change retains every waypoint and the movement ID while starting
    /// the new rate at the position already visible when the packet arrives.
    pub fn apply_reaffirm(&mut self, event: &ActorRunReaffirmed, now_ms: u64) -> bool {
        if self.plan.source != MotionPlanSource::Assistant
            || event.movement_id != self.plan.movement_id
            || event.actor_id != self.plan.actor_id
            || event.map_id != self.plan.map_id
            || event.run_id != self.plan.run_id
            || event.assistant_runtime_revision != self.plan.assistant_runtime_revision
            || event.reaffirm_seq == 0
            || event.reaffirm_seq <= self.last_reaffirm_seq
            || event.speed == 0
            || event.speed > u16::from(crate::SOURCE_MAX_SPEED)
        {
            return false;
        }
        let speed = event.speed as u8;
        self.apply_source_run_speed(speed, now_ms);
        self.last_reaffirm_seq = event.reaffirm_seq;
        true
    }

    fn sample_cursor(&self, now_ms: u64) -> (ActorMotionSample, usize) {
        let mut position = self.segment.from;
        let mut direction = self.segment.direction;
        let mut seconds = now_ms.saturating_sub(self.segment.local_started_at_ms) as f32 / 1_000.0;
        let speed = self.segment.speed;
        // A route starts on its first leg; after a speed change it keeps the
        // direction already drawn.
        let mut shown = (self.segment.waypoint_index > 0).then_some(direction);

        for (waypoint_index, &(waypoint_x, waypoint_y)) in self
            .plan
            .waypoints
            .iter()
            .enumerate()
            .skip(self.segment.waypoint_index)
        {
            let waypoint = RemoteMotionPoint {
                x: f32::from(waypoint_x),
                y: f32::from(waypoint_y),
            };
            let dx = waypoint.x - position.x;
            let dy = waypoint.y - position.y;
            if dx.abs() > f32::EPSILON || dy.abs() > f32::EPSILON {
                let route = self.plan.waypoints[waypoint_index..]
                    .iter()
                    .map(|&(x, y)| (f32::from(x), f32::from(y)));
                direction =
                    crate::shown_run_direction(shown, (position.x, position.y), route, speed)
                        .unwrap_or(direction);
                shown = Some(direction);
            }
            let (x_per_second, y_per_second) = crate::source_axis_pixels_per_second(speed);
            let segment_seconds = (dx.abs() / x_per_second.max(f32::EPSILON))
                .max(dy.abs() / y_per_second.max(f32::EPSILON));
            if seconds < segment_seconds {
                let step = advance_source_waypoint(
                    (position.x, position.y),
                    (waypoint.x, waypoint.y),
                    speed,
                    seconds,
                );
                return (
                    ActorMotionSample {
                        position: RemoteMotionPoint {
                            x: step.x,
                            y: step.y,
                        },
                        direction,
                        moving: !step.reached,
                    },
                    waypoint_index,
                );
            }
            seconds = (seconds - segment_seconds).max(0.0);
            position = waypoint;
        }

        (
            ActorMotionSample {
                position,
                direction,
                moving: false,
            },
            self.plan.waypoints.len(),
        )
    }

    pub fn accepts_stop(&self, stopped: &ActorMotionStopped) -> bool {
        self.plan.movement_id == stopped.movement_id
            && self.plan.actor_id == stopped.actor_id
            && self.plan.map_id == stopped.map_id
    }
}

#[cfg(test)]
#[path = "server_motion_tests.rs"]
mod tests;
