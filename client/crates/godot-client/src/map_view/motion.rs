//! How smoothly the hero moves on screen, for the E2E render report.

use glam::Vec2;

/// Display frames drawn while the hero walks, and how many of them left the
/// hero where the previous frame drew it. Moving only on 40 ms source ticks
/// freezes about half of the frames at 60 Hz (a visible judder); drawing the
/// in-between position freezes almost none.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HeroMotionStats {
    pub moving_frames: u32,
    pub frozen_frames: u32,
    last: Option<Vec2>,
}

impl HeroMotionStats {
    /// Record one drawn frame with the hero at `drawn`.
    pub fn observe(&mut self, moving: bool, drawn: Vec2) {
        if moving {
            if let Some(last) = self.last {
                self.moving_frames = self.moving_frames.saturating_add(1);
                if last.distance_squared(drawn) < 1e-4 {
                    self.frozen_frames = self.frozen_frames.saturating_add(1);
                }
            }
        }
        self.last = Some(drawn);
    }
}
