use super::manual_path::ManualMotion;
use crate::{ActorMotionTrack, MapCoord, RemoteMotionPoint, RemoteMotionTrack};
use std::collections::HashMap;

/// Render-clock state only. Received gameplay state remains immutable.
#[derive(Default)]
pub struct RemotePresentation {
    pub(super) map_id: String,
    pub(super) observed: HashMap<String, RemoteMotionTrack>,
    pub(super) planned: HashMap<String, PlannedMotion>,
    pub(super) manual: HashMap<String, ManualMotion>,
    pub(super) jumps: HashMap<String, super::jump::RemoteJump>,
    pub(super) next_manual_request_id: u64,
    /// Where an actor was drawn when a `Replanned` stop ended its plan, and
    /// when: the start of the blend into the plan of the same batch.
    pub(super) replanned_from: HashMap<String, (RemoteMotionPoint, u64)>,
}

/// The typed plan, not an older NpcVisibility snapshot, owns mount pose while
/// its route is being sampled. Gameplay state itself remains authoritative.
pub(super) struct PlannedMotion {
    pub(super) track: ActorMotionTrack,
    pub(super) mounted: bool,
    /// Raw PlayerRun changes an active source destination at the next
    /// nonterminal waypoint without replacing this typed assistant route.
    pub(super) deferred_manual: Option<DeferredPlannedRun>,
    /// A replacing plan that starts a little away from where the actor was
    /// drawn: the gap, faded out over `PLAN_BLEND_MS` (no visible jump).
    pub(super) blend: Option<PlanBlend>,
}

/// Plans that start further than this from the drawn position are real
/// corrections and snap, as before.
pub(super) const PLAN_BLEND_MAX: (f32, f32) = (128.0, 64.0);
/// How long a small start gap takes to fade out (four source ticks).
pub(super) const PLAN_BLEND_MS: u64 = 160;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct PlanBlend {
    /// Drawn position minus the new plan's position when the plan arrived.
    pub(super) offset: RemoteMotionPoint,
    pub(super) started_ms: u64,
}

impl PlanBlend {
    /// `position` shifted by what is left of the gap at `now_ms`.
    pub(super) fn apply(&self, position: RemoteMotionPoint, now_ms: u64) -> RemoteMotionPoint {
        let elapsed = now_ms.saturating_sub(self.started_ms);
        if elapsed >= PLAN_BLEND_MS {
            return position;
        }
        let left = 1.0 - elapsed as f32 / PLAN_BLEND_MS as f32;
        RemoteMotionPoint {
            x: position.x + self.offset.x * left,
            y: position.y + self.offset.y * left,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct DeferredPlannedRun {
    pub(super) destination: MapCoord,
    pub(super) boundary_index: usize,
    pub(super) boundary: MapCoord,
    pub(super) mounted: bool,
    pub(super) speed: u8,
}
