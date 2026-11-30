//! Server-authored motion-plan presentation.
//!
//! The server owns the route and authoritative actor state.  The client owns
//! only continuous sampling of that immutable route on its render clock.

use crate::{advance_source_waypoint, source_direction_from_vector, RemoteMotionPoint};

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

/// Maps server timestamps onto the client's controlled render timeline without
/// mixing wall-clock and logical-clock domains.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ServerTimelineAnchor {
    server_time_ms: Option<u64>,
    /// Latest local observation of this server timestamp. Server-time decisions
    /// must continue to follow repeated heartbeats while simulation is paused.
    local_time_ms: u64,
    /// First local observation of this server timestamp. Repeated heartbeats
    /// must not shift the start of an already-authoritative motion plan.
    motion_local_time_ms: u64,
}

impl ServerTimelineAnchor {
    pub fn observe(&mut self, server_time_ms: u64, local_time_ms: u64) {
        if self
            .server_time_ms
            .is_none_or(|current| server_time_ms >= current)
        {
            if self.server_time_ms != Some(server_time_ms) {
                self.motion_local_time_ms = local_time_ms;
            }
            self.server_time_ms = Some(server_time_ms);
            self.local_time_ms = local_time_ms;
        }
    }

    pub fn local_time_for(&self, server_time_ms: u64, fallback_local_ms: u64) -> u64 {
        let Some(anchor_server_ms) = self.server_time_ms else {
            return fallback_local_ms;
        };
        if server_time_ms <= anchor_server_ms {
            self.motion_local_time_ms
                .saturating_sub(anchor_server_ms - server_time_ms)
        } else {
            self.motion_local_time_ms
                .saturating_add(server_time_ms - anchor_server_ms)
        }
    }

    /// Estimate the current authoritative server timestamp on the client
    /// render timeline. Until the first heartbeat establishes an anchor, no
    /// server-time decision can be made safely.
    pub fn server_time_for(&self, local_time_ms: u64) -> Option<u64> {
        self.server_time_ms.map(|anchor_server_ms| {
            if local_time_ms <= self.local_time_ms {
                anchor_server_ms.saturating_sub(self.local_time_ms - local_time_ms)
            } else {
                anchor_server_ms.saturating_add(local_time_ms - self.local_time_ms)
            }
        })
    }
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
                direction = source_direction_from_vector(dx, dy);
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
mod tests {
    use super::*;

    fn plan() -> ActorMotionPlan {
        ActorMotionPlan {
            movement_id: 9,
            actor_id: "entity/player/侠客".into(),
            map_id: "武夷山".into(),
            server_started_at_ms: 10_000,
            from_x: 100,
            from_y: 100,
            waypoints: vec![(300, 100), (300, 200)],
            speed: 4,
            direction: 6,
            mounted: false,
            source: MotionPlanSource::Assistant,
            run_id: 7,
            assistant_runtime_revision: 2,
            requested_destination: Some((340, 215)),
        }
    }

    #[test]
    fn samples_every_render_instant_across_waypoints() {
        let track = ActorMotionTrack::new(plan(), 1_000).unwrap();
        assert_eq!(track.plan.requested_destination, Some((340, 215)));
        assert_eq!(track.plan.waypoints.last(), Some(&(300, 200)));
        assert_eq!(
            track.sample(1_500).position,
            RemoteMotionPoint { x: 200.0, y: 100.0 }
        );
        assert_eq!(
            track.sample(2_000).position,
            RemoteMotionPoint { x: 300.0, y: 100.0 }
        );
        assert_eq!(
            track.sample(2_500).position,
            RemoteMotionPoint { x: 300.0, y: 150.0 }
        );
        assert_eq!(
            track.sample(3_000).position,
            RemoteMotionPoint { x: 300.0, y: 200.0 }
        );
        assert!(!track.sample(3_000).moving);
    }

    #[test]
    fn pause_is_naturally_stable_when_render_time_does_not_advance() {
        let track = ActorMotionTrack::new(plan(), 500).unwrap();
        assert_eq!(track.sample(900), track.sample(900));
    }

    #[test]
    fn stale_stop_cannot_terminate_a_newer_plan() {
        let track = ActorMotionTrack::new(plan(), 0).unwrap();
        let stale = ActorMotionStopped {
            movement_id: 8,
            actor_id: track.actor_id().into(),
            map_id: track.map_id().into(),
            server_time_ms: 11_000,
            x: 120,
            y: 100,
            direction: 6,
            reason: MotionStopReason::Replanned,
        };
        assert!(!track.accepts_stop(&stale));
    }

    #[test]
    fn heartbeat_anchor_replays_a_plan_from_its_server_start_time() {
        let mut anchor = ServerTimelineAnchor::default();
        assert_eq!(anchor.server_time_for(2_000), None);
        anchor.observe(10_000, 2_000);
        assert_eq!(anchor.local_time_for(9_500, 2_100), 1_500);
        assert_eq!(anchor.local_time_for(10_250, 2_100), 2_250);
        assert_eq!(anchor.server_time_for(2_250), Some(10_250));
        assert_eq!(anchor.server_time_for(1_500), Some(9_500));
    }

    #[test]
    fn duplicate_server_heartbeat_does_not_reanchor_local_motion_time() {
        // Arrange: the render clock has advanced 1 second while the paused
        // server still emits heartbeats with its previous timestamp.
        let mut anchor = ServerTimelineAnchor::default();
        anchor.observe(1_120, 8_376);

        // Act: a duplicate heartbeat arrives before the server catches up.
        anchor.observe(1_120, 9_376);

        // Assert: when the server advances and starts a plan, both clocks map
        // that plan to the same logical instant instead of delaying it 1 second.
        assert_eq!(anchor.local_time_for(2_120, 9_376), 9_376);
    }

    #[test]
    fn duplicate_server_heartbeat_still_reanchors_server_time_for_expiry() {
        // Arrange: the server clock is paused while the client clock advances.
        let mut anchor = ServerTimelineAnchor::default();
        anchor.observe(1_120, 8_376);

        // Act: another heartbeat reports the same server time one local second later.
        anchor.observe(1_120, 9_376);

        // Assert: guild deadlines use the latest heartbeat, not the motion anchor.
        assert_eq!(anchor.server_time_for(9_576), Some(1_320));
    }

    #[test]
    fn accepted_mid_run_speed_change_reanchors_without_a_position_jump() {
        // Arrange: 2 speed has carried the same retained route for 500 ms.
        let mut initial = plan();
        initial.speed = 2;
        let mut track = ActorMotionTrack::new(initial.clone(), 1_000).unwrap();
        let reaffirm = ActorRunReaffirmed {
            movement_id: initial.movement_id,
            reaffirm_seq: 1,
            actor_id: initial.actor_id.clone(),
            map_id: initial.map_id.clone(),
            server_time_ms: 10_500,
            x: 150,
            y: 100,
            dest_x: 300,
            dest_y: 200,
            speed: 4,
            run_id: initial.run_id,
            assistant_runtime_revision: initial.assistant_runtime_revision,
        };
        let before = track.sample(1_500);

        // Act
        let accepted = track.apply_reaffirm(&reaffirm, 1_500);

        // Assert: position is continuous, future frames use speed 4, and the
        // source route and movement ID remain the same across its waypoint.
        assert!(accepted);
        assert_eq!(before.position, RemoteMotionPoint { x: 150.0, y: 100.0 });
        assert_eq!(track.sample(1_500), before);
        assert_eq!(
            track.sample(1_750).position,
            RemoteMotionPoint { x: 200.0, y: 100.0 }
        );
        assert_eq!(
            track.sample(2_500).position,
            RemoteMotionPoint { x: 300.0, y: 125.0 }
        );
        assert_eq!(track.movement_id(), initial.movement_id);
        assert_eq!(track.plan.waypoints, initial.waypoints);
    }

    #[test]
    fn stale_or_mismatched_reaffirm_cannot_change_an_active_track() {
        // Arrange
        let mut track = ActorMotionTrack::new(plan(), 1_000).unwrap();
        let mut event = ActorRunReaffirmed {
            movement_id: track.movement_id(),
            reaffirm_seq: 1,
            actor_id: track.actor_id().into(),
            map_id: track.map_id().into(),
            server_time_ms: 10_500,
            x: 200,
            y: 100,
            dest_x: 300,
            dest_y: 200,
            speed: 2,
            run_id: track.run_id(),
            assistant_runtime_revision: 2,
        };

        // Act
        assert!(track.apply_reaffirm(&event, 1_500));
        let accepted_sample = track.sample(1_750);
        let duplicate = track.apply_reaffirm(&event, 1_750);
        event.reaffirm_seq = 2;
        event.movement_id += 1;
        let newer_plan_id = track.apply_reaffirm(&event, 1_750);
        event.movement_id -= 1;
        event.map_id = "别图".into();
        let wrong_map = track.apply_reaffirm(&event, 1_750);

        // Assert
        assert!(!duplicate);
        assert!(!newer_plan_id);
        assert!(!wrong_map);
        assert_eq!(track.sample(1_750), accepted_sample);
    }
}
