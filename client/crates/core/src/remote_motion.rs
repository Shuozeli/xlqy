#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RemoteMotionPoint {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RemoteMotionTrack {
    from: RemoteMotionPoint,
    target: RemoteMotionPoint,
    started_at_ms: u64,
    duration_ms: u64,
}

impl RemoteMotionTrack {
    pub fn new(position: RemoteMotionPoint, now_ms: u64) -> Self {
        Self {
            from: position,
            target: position,
            started_at_ms: now_ms,
            duration_ms: 1,
        }
    }

    pub fn position_at(self, now_ms: u64) -> RemoteMotionPoint {
        let elapsed = now_ms.saturating_sub(self.started_at_ms);
        let fraction = (elapsed as f32 / self.duration_ms.max(1) as f32).clamp(0.0, 1.0);
        RemoteMotionPoint {
            x: self.from.x + (self.target.x - self.from.x) * fraction,
            y: self.from.y + (self.target.y - self.from.y) * fraction,
        }
    }

    pub fn observe(
        &mut self,
        target: RemoteMotionPoint,
        now_ms: u64,
        duration_ms: u64,
        snap: bool,
    ) -> RemoteMotionPoint {
        let current = self.position_at(now_ms);
        if target != self.target {
            self.from = if snap { target } else { current };
            self.target = target;
            self.started_at_ms = now_ms;
            self.duration_ms = if snap { 1 } else { duration_ms.max(1) };
        }
        self.position_at(now_ms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_second_authoritative_samples_render_continuously() {
        let mut track = RemoteMotionTrack::new(RemoteMotionPoint { x: 0.0, y: 0.0 }, 0);
        track.observe(RemoteMotionPoint { x: 100.0, y: 50.0 }, 0, 1_000, false);
        assert_eq!(
            track.position_at(500),
            RemoteMotionPoint { x: 50.0, y: 25.0 }
        );
        track.observe(RemoteMotionPoint { x: 200.0, y: 100.0 }, 500, 1_000, false);
        assert_eq!(
            track.position_at(500),
            RemoteMotionPoint { x: 50.0, y: 25.0 }
        );
        assert_eq!(
            track.position_at(1_000),
            RemoteMotionPoint { x: 125.0, y: 62.5 }
        );
    }

    #[test]
    fn explicit_teleport_snaps_without_interpolation() {
        let mut track = RemoteMotionTrack::new(RemoteMotionPoint { x: 10.0, y: 20.0 }, 0);
        assert_eq!(
            track.observe(RemoteMotionPoint { x: 900.0, y: 800.0 }, 10, 1_000, true),
            RemoteMotionPoint { x: 900.0, y: 800.0 }
        );
    }
}
