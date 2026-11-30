//! `KmNpc::OnJump` (blade2 KmNpc.cpp:898-923), one 40 ms source tick at a time.
//!
//! `DoJump` stores `CosX/CosY = D * 1000 / Dt` and `m_OriginDir = Dt / 8`.
//! Each tick `OnJump` computes `Ox = Origin + Frame * (Dt / 8) * Cos / 1000`
//! from the frame *before* `NextFrame` advances it, then, on frames 2..=8,
//! moves there and lifts the sprite by `Dy[Frame] * 16`. The actor therefore
//! lands at seven eighths of the requested distance, on frame 8, and stands
//! when the 10-frame clip wraps to frame 0.

use super::model::{
    source_distance, JUMP_ARC, JUMP_ARC_UNIT, JUMP_CHECKPOINT_X, JUMP_CHECKPOINT_Y, JUMP_FRAMES,
    JUMP_FRAME_INTERVAL,
};

/// Ticks from take-off until `OnJump` stands: 10 frames of 2 ticks.
pub const JUMP_FLIGHT_TICKS: u32 = JUMP_FRAMES as u32 * (JUMP_FRAME_INTERVAL as u32 + 2);

/// What one source tick of the flight produced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JumpTick {
    pub position: (i32, i32),
    /// `m_Z`: how far the sprite is lifted above `position`.
    pub z: i32,
    /// An `NM_SPC_POS` to send for this tick.
    pub checkpoint: Option<(i32, i32)>,
    /// `ChangeState(NPC_STAND)` happened on this tick (or earlier).
    pub landed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JumpFlight {
    origin: (i32, i32),
    dest: (i32, i32),
    cos: (i32, i32),
    step: i32,
    frame: u8,
    timer: u8,
    position: (i32, i32),
    z: i32,
    last_sent: (i32, i32),
    landed: bool,
}

impl JumpFlight {
    /// `None` when `dest` is the take-off point (`if (Dt <= 0) return`).
    #[must_use]
    pub fn new(origin: (i32, i32), dest: (i32, i32)) -> Option<Self> {
        let (dx, dy) = (dest.0 - origin.0, dest.1 - origin.1);
        let distance = source_distance(dx, dy);
        if distance <= 0 {
            return None;
        }
        Some(Self {
            origin,
            dest,
            cos: (dx * 1000 / distance, dy * 1000 / distance),
            step: distance / 8,
            frame: 0,
            timer: 0,
            position: origin,
            z: 0,
            last_sent: origin,
            landed: false,
        })
    }

    /// The flight after `ticks` source ticks, for replaying a remote jump.
    #[must_use]
    pub fn after_ticks(origin: (i32, i32), dest: (i32, i32), ticks: u32) -> Option<Self> {
        let mut flight = Self::new(origin, dest)?;
        for _ in 0..ticks.min(JUMP_FLIGHT_TICKS) {
            flight.tick();
        }
        Some(flight)
    }

    fn offset(&self, frame: u8) -> (i32, i32) {
        let along = i32::from(frame) * self.step;
        (
            self.origin.0 + along * self.cos.0 / 1000,
            self.origin.1 + along * self.cos.1 / 1000,
        )
    }

    /// Where `OnJump` leaves the actor: frame 8 applies the frame-7 offset.
    #[must_use]
    pub fn landing(&self) -> (i32, i32) {
        self.offset(7)
    }

    #[must_use]
    pub fn origin(&self) -> (i32, i32) {
        self.origin
    }

    #[must_use]
    pub fn dest(&self) -> (i32, i32) {
        self.dest
    }

    #[must_use]
    pub fn position(&self) -> (i32, i32) {
        self.position
    }

    #[must_use]
    pub fn z(&self) -> i32 {
        self.z
    }

    #[must_use]
    pub fn landed(&self) -> bool {
        self.landed
    }

    /// One source tick of `OnJump`. Checkpoints follow the source cadence
    /// (more than 64 x or 32 y since the last one) and, as a remake addition
    /// that keeps the server on the real landing point, the landing itself.
    pub fn tick(&mut self) -> JumpTick {
        if self.landed {
            return self.report(None);
        }
        let next = self.offset(self.frame);
        let previous_timer = self.timer;
        self.timer = self.timer.saturating_add(1);
        if previous_timer > JUMP_FRAME_INTERVAL {
            self.timer = 0;
            self.frame = (self.frame + 1) % JUMP_FRAMES;
            if (2..9).contains(&self.frame) {
                self.position = next;
                self.z = JUMP_ARC[usize::from(self.frame)] * JUMP_ARC_UNIT;
            }
            if self.frame == 0 {
                self.landed = true;
                self.z = 0;
            }
        }
        let moved = (self.position.0 - self.last_sent.0).abs() > JUMP_CHECKPOINT_X
            || (self.position.1 - self.last_sent.1).abs() > JUMP_CHECKPOINT_Y;
        let checkpoint =
            (moved || (self.landed && self.position != self.last_sent)).then_some(self.position);
        if let Some(point) = checkpoint {
            self.last_sent = point;
        }
        self.report(checkpoint)
    }

    fn report(&self, checkpoint: Option<(i32, i32)>) -> JumpTick {
        JumpTick {
            position: self.position,
            z: self.z,
            checkpoint,
            landed: self.landed,
        }
    }
}
