use std::time::Duration;

/// Time source for all client-side presentation and prediction.
pub trait RenderClock: Send + Sync {
    fn sample(&mut self, wall_now: Duration) -> Duration;
    fn pause(&mut self, wall_now: Duration) -> Result<(), &'static str>;
    fn resume(&mut self, wall_now: Duration) -> Result<(), &'static str>;
    fn advance(&mut self, delta: Duration) -> Result<(), &'static str>;
    fn is_paused(&self) -> bool;
}

#[derive(Default)]
pub struct SystemRenderClock;

impl RenderClock for SystemRenderClock {
    fn sample(&mut self, wall_now: Duration) -> Duration {
        wall_now
    }

    fn pause(&mut self, _wall_now: Duration) -> Result<(), &'static str> {
        Err("the production render clock cannot be paused")
    }

    fn resume(&mut self, _wall_now: Duration) -> Result<(), &'static str> {
        Err("the production render clock cannot be resumed")
    }

    fn advance(&mut self, _delta: Duration) -> Result<(), &'static str> {
        Err("the production render clock cannot be advanced")
    }

    fn is_paused(&self) -> bool {
        false
    }
}

#[derive(Default)]
pub struct ControlledRenderClock {
    logical_now: Duration,
    last_wall: Duration,
    paused: bool,
}

impl RenderClock for ControlledRenderClock {
    fn sample(&mut self, wall_now: Duration) -> Duration {
        if !self.paused {
            self.logical_now = self
                .logical_now
                .saturating_add(wall_now.saturating_sub(self.last_wall));
        }
        self.last_wall = wall_now;
        self.logical_now
    }

    fn pause(&mut self, wall_now: Duration) -> Result<(), &'static str> {
        self.sample(wall_now);
        self.paused = true;
        Ok(())
    }

    fn resume(&mut self, wall_now: Duration) -> Result<(), &'static str> {
        self.last_wall = wall_now;
        self.paused = false;
        Ok(())
    }

    fn advance(&mut self, delta: Duration) -> Result<(), &'static str> {
        if !self.paused {
            return Err("render clock must be paused before advancing");
        }
        self.logical_now = self.logical_now.saturating_add(delta);
        Ok(())
    }

    fn is_paused(&self) -> bool {
        self.paused
    }
}

#[derive(Debug, Clone, Copy)]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub enum ClockCommand {
    Pause,
    Resume,
    Advance(Duration),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pause_advance_resume_excludes_paused_wall_time() {
        let mut clock = ControlledRenderClock::default();
        assert_eq!(
            clock.sample(Duration::from_millis(20)),
            Duration::from_millis(20)
        );
        clock.pause(Duration::from_millis(30)).unwrap();
        assert_eq!(
            clock.sample(Duration::from_secs(9)),
            Duration::from_millis(30)
        );
        clock.advance(Duration::from_millis(125)).unwrap();
        assert_eq!(
            clock.sample(Duration::from_secs(10)),
            Duration::from_millis(155)
        );
        clock.resume(Duration::from_secs(10)).unwrap();
        assert_eq!(
            clock.sample(Duration::from_millis(10_020)),
            Duration::from_millis(175)
        );
    }

    #[test]
    fn running_clock_rejects_manual_advance() {
        let mut clock = ControlledRenderClock::default();
        assert_eq!(
            clock.advance(Duration::from_millis(1)),
            Err("render clock must be paused before advancing")
        );
    }
}

/// The presentation clock every client system samples (`now`, `delta`).
#[derive(bevy::prelude::Resource)]
pub(crate) struct RenderTimeline {
    pub(crate) source: Box<dyn RenderClock>,
    pub(crate) now: std::time::Duration,
    pub(crate) delta: std::time::Duration,
    pub(crate) paused: bool,
}

impl RenderTimeline {
    pub(crate) fn new(controlled: bool) -> Self {
        let source: Box<dyn RenderClock> = if controlled {
            Box::new(ControlledRenderClock::default())
        } else {
            Box::new(SystemRenderClock)
        };
        Self {
            source,
            now: std::time::Duration::ZERO,
            delta: std::time::Duration::ZERO,
            paused: false,
        }
    }

    pub(crate) fn now_seconds(&self) -> f64 {
        self.now.as_secs_f64()
    }

    pub(crate) fn delta_seconds(&self) -> f32 {
        self.delta.as_secs_f32()
    }
}
