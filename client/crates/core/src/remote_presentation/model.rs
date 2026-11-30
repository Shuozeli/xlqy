use super::manual_path::ManualMotion;
use crate::{ActorMotionTrack, MapCoord, RemoteMotionTrack};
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
}

/// The typed plan, not an older NpcVisibility snapshot, owns mount pose while
/// its route is being sampled. Gameplay state itself remains authoritative.
pub(super) struct PlannedMotion {
    pub(super) track: ActorMotionTrack,
    pub(super) mounted: bool,
    /// Raw PlayerRun changes an active source destination at the next
    /// nonterminal waypoint without replacing this typed assistant route.
    pub(super) deferred_manual: Option<DeferredPlannedRun>,
}

#[derive(Clone, Copy)]
pub(super) struct DeferredPlannedRun {
    pub(super) destination: MapCoord,
    pub(super) boundary_index: usize,
    pub(super) boundary: MapCoord,
    pub(super) mounted: bool,
    pub(super) speed: u8,
}
