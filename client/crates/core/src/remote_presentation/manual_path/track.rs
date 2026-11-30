use super::model::{ManualMotion, ManualPathTrack, ManualPhase, ManualSample};
use crate::{
    advance_source_waypoint, source_axis_pixels_per_second, source_direction_from_vector,
    RemoteMotionPoint,
};

impl ManualMotion {
    pub(super) fn is_running(&self, now_ms: u64) -> bool {
        match &self.phase {
            ManualPhase::AwaitingPath => true,
            ManualPhase::Unavailable => false,
            ManualPhase::Routed(track) => track.sample(now_ms).moving,
        }
    }

    pub(super) fn change_speed(&mut self, speed: u8, now_ms: u64) {
        self.speed = speed;
        if let ManualPhase::Routed(track) = &mut self.phase {
            track.change_speed(speed, now_ms);
        }
    }

    pub(in crate::remote_presentation) fn sample(&self, now_ms: u64) -> ManualSample {
        match &self.phase {
            ManualPhase::AwaitingPath | ManualPhase::Unavailable => ManualSample {
                position: self.start,
                direction: self.direction,
                moving: false,
            },
            ManualPhase::Routed(track) => track.sample(now_ms),
        }
    }
}

impl ManualPathTrack {
    pub(super) fn first_reached_nonterminal_waypoint(
        &self,
        now_ms: u64,
    ) -> Option<RemoteMotionPoint> {
        let mut position = self.from;
        let mut seconds = now_ms.saturating_sub(self.started_at_ms) as f32 / 1_000.0;
        let (x_rate, y_rate) = source_axis_pixels_per_second(self.speed);
        for (index, waypoint) in self.waypoints.iter().enumerate().skip(self.waypoint_index) {
            let segment_seconds = ((waypoint.x - position.x).abs() / x_rate)
                .max((waypoint.y - position.y).abs() / y_rate);
            if seconds < segment_seconds {
                return None;
            }
            if index + 1 < self.waypoints.len() {
                return Some(*waypoint);
            }
            seconds = (seconds - segment_seconds).max(0.0);
            position = *waypoint;
        }
        None
    }

    fn change_speed(&mut self, speed: u8, now_ms: u64) {
        if self.speed == speed {
            return;
        }
        let (sample, mut waypoint_index) = self.sample_cursor(now_ms);
        // At the exact source waypoint tick, a speed-changing Run can arrive
        // before OnRun checks its changed destination. Keep that zero-length
        // boundary visible to the deferred-replan check in this frame.
        if waypoint_index > 0
            && waypoint_index < self.waypoints.len()
            && sample.position == self.waypoints[waypoint_index - 1]
        {
            waypoint_index -= 1;
        }
        self.from = sample.position;
        self.direction = sample.direction;
        self.started_at_ms = now_ms;
        self.waypoint_index = waypoint_index;
        self.speed = speed;
    }

    pub(super) fn sample(&self, now_ms: u64) -> ManualSample {
        self.sample_cursor(now_ms).0
    }

    fn sample_cursor(&self, now_ms: u64) -> (ManualSample, usize) {
        let mut position = self.from;
        let mut direction = self.direction;
        let mut seconds = now_ms.saturating_sub(self.started_at_ms) as f32 / 1_000.0;
        for (index, waypoint) in self.waypoints.iter().enumerate().skip(self.waypoint_index) {
            let dx = waypoint.x - position.x;
            let dy = waypoint.y - position.y;
            if dx.abs() > f32::EPSILON || dy.abs() > f32::EPSILON {
                direction = source_direction_from_vector(dx, dy);
            }
            let (x_rate, y_rate) = source_axis_pixels_per_second(self.speed);
            let segment_seconds = (dx.abs() / x_rate).max(dy.abs() / y_rate);
            if seconds < segment_seconds {
                let step = advance_source_waypoint(
                    (position.x, position.y),
                    (waypoint.x, waypoint.y),
                    self.speed,
                    seconds,
                );
                return (
                    ManualSample {
                        position: RemoteMotionPoint {
                            x: step.x,
                            y: step.y,
                        },
                        direction,
                        moving: !step.reached,
                    },
                    index,
                );
            }
            seconds = (seconds - segment_seconds).max(0.0);
            position = *waypoint;
        }
        (
            ManualSample {
                position,
                direction,
                moving: false,
            },
            self.waypoints.len(),
        )
    }
}
