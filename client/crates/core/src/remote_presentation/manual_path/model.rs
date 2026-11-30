use crate::{MapCoord, PathResponse, RemoteMotionPoint};

/// One legacy NM_SPC_RUN, distinct from an assistant-owned ActorMotionPlan.
/// The original remote client ignores the packet's origin and paths from its
/// current Mpc position to this raw destination.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManualPlayerRun {
    pub actor_id: String,
    pub map_id: String,
    pub destination: MapCoord,
    pub speed: u8,
    pub mounted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManualPlayerStand {
    pub actor_id: String,
    pub map_id: String,
    pub position: MapCoord,
}

/// A local, per-actor request token. It is not a server movement ID and is
/// never transmitted as part of the source-compatible Run packet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManualPathRequest {
    pub actor_id: String,
    pub map_id: String,
    pub request_id: u64,
    pub start: MapCoord,
    pub destination: MapCoord,
    pub mounted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManualPathReply {
    pub request: ManualPathRequest,
    /// Only a verified FlatBuffers S2cPathResponse can populate this value.
    pub path: Option<PathResponse>,
}

pub(in crate::remote_presentation) struct ManualMotion {
    pub(super) request: ManualPathRequest,
    /// Repeated Run changes the raw destination without immediately changing
    /// the path; source OnRun re-paths at the next nonterminal waypoint.
    pub(super) deferred_destination: Option<MapCoord>,
    pub(super) start: RemoteMotionPoint,
    pub(super) direction: u8,
    pub(super) speed: u8,
    pub(in crate::remote_presentation) mounted: bool,
    pub(super) phase: ManualPhase,
}

pub(super) enum ManualPhase {
    AwaitingPath,
    /// A missing or malformed source path holds the last known source pose.
    /// Generic visibility interpolation must not become a straight-line route.
    Unavailable,
    Routed(ManualPathTrack),
}

pub(super) struct ManualPathTrack {
    pub from: RemoteMotionPoint,
    pub waypoints: Vec<RemoteMotionPoint>,
    pub started_at_ms: u64,
    pub waypoint_index: usize,
    pub speed: u8,
    pub direction: u8,
}

#[derive(Clone, Copy)]
pub(in crate::remote_presentation) struct ManualSample {
    pub(in crate::remote_presentation) position: RemoteMotionPoint,
    pub(in crate::remote_presentation) direction: u8,
    pub(in crate::remote_presentation) moving: bool,
}
