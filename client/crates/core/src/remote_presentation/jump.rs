//! Another player's jump (`NM_SPC_JUMP` rebroadcast). Each viewer replays
//! the same `OnJump` arc from the announced take-off to the landing point;
//! the server never teleports the jumper, so the presentation owns the arc.

use super::RemotePresentation;
use crate::jump::{JumpFlight, PlayerJump, JUMP_FLIGHT_TICKS};
use crate::{Entity, RemoteMotionPoint, RemoteMotionTrack, SOURCE_TICK_MS};

/// Source `NPC_JUMP` entity state.
const JUMP_STATE: i64 = 6;
const DEAD_STATE: i64 = 8;

#[derive(Clone, Copy, Debug)]
pub(super) struct RemoteJump {
    from: (i32, i32),
    to: (i32, i32),
    started_at_ms: u64,
}

impl RemotePresentation {
    /// `DoJump` replaces the remote actor's run: its route stops here.
    pub fn apply_jump(&mut self, jump: &PlayerJump, now_ms: u64) {
        self.planned.remove(&jump.entity_id);
        self.manual.remove(&jump.entity_id);
        self.jumps.insert(
            jump.entity_id.clone(),
            RemoteJump {
                from: (i32::from(jump.from.0), i32::from(jump.from.1)),
                to: (i32::from(jump.to.0), i32::from(jump.to.1)),
                started_at_ms: now_ms,
            },
        );
    }

    /// The lifted arc position while `entity` is in flight. Once it lands the
    /// actor restarts its observed track at the authoritative position.
    pub(super) fn jump_point(
        &mut self,
        entity: &mut Entity,
        now_ms: u64,
    ) -> Option<RemoteMotionPoint> {
        let jump = *self.jumps.get(&entity.id)?;
        let elapsed = now_ms.saturating_sub(jump.started_at_ms);
        let ticks = u32::try_from(elapsed / SOURCE_TICK_MS as u64).unwrap_or(u32::MAX);
        let flight = JumpFlight::after_ticks(jump.from, jump.to, ticks)
            .filter(|flight| !flight.landed() && ticks < JUMP_FLIGHT_TICKS)
            .filter(|_| entity.state != DEAD_STATE);
        let Some(flight) = flight else {
            self.jumps.remove(&entity.id);
            let landed = RemoteMotionPoint {
                x: entity.x as f32,
                y: entity.y as f32,
            };
            self.observed
                .insert(entity.id.clone(), RemoteMotionTrack::new(landed, now_ms));
            return None;
        };
        let (x, y) = flight.position();
        entity.state = JUMP_STATE;
        entity.appearance_action = 0;
        entity.direction = i64::from(crate::source_direction_from_vector(
            (jump.to.0 - jump.from.0) as f32,
            (jump.to.1 - jump.from.1) as f32,
        ));
        Some(RemoteMotionPoint {
            x: x as f32,
            y: (y - flight.z()) as f32,
        })
    }

    /// Current vertical jump lift (`m_Z`, in pixels) for a remote actor in
    /// mid-flight, or `0` when grounded. Used to keep painter-order quads on
    /// the ground while drawing lifted sprites and owner-attached magic.
    pub fn jump_lift(&self, entity_id: &str, now_ms: u64) -> i32 {
        let Some(jump) = self.jumps.get(entity_id) else {
            return 0;
        };
        let elapsed = now_ms.saturating_sub(jump.started_at_ms);
        let ticks = u32::try_from(elapsed / SOURCE_TICK_MS as u64).unwrap_or(u32::MAX);
        JumpFlight::after_ticks(jump.from, jump.to, ticks)
            .filter(|flight| !flight.landed() && ticks < JUMP_FLIGHT_TICKS)
            .map_or(0, |flight| flight.z())
    }
}
