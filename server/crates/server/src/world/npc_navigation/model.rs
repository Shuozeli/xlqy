use crate::world::route_planning::NextRoute;
use xlqy3_shared::models::{EntityKind, EntityState};

/// Only the authoritative fields needed by the source collision/movement gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NpcNavigationState {
    pub entity_kind: EntityKind,
    pub x: u16,
    pub y: u16,
    pub direction: u8,
    pub state: EntityState,
    pub speed: u8,
    pub flying: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NavigationFrame {
    Moved,
    Arrived,
    Blocked,
    Interrupted,
}

/// A route cursor survives frame boundaries; movement never refinds a route
/// from the middle of a segment or guesses a straight line to its final point.
#[derive(Debug, Clone)]
pub(crate) struct NpcNavigationRoute {
    pub(super) map_name: String,
    pub(super) waypoints: Vec<(u16, u16)>,
    pub(super) waypoint_index: usize,
    pub(super) requested_destination: (u16, u16),
    pub(super) pending_destination: Option<(u16, u16)>,
    pub(super) next_route: Option<NextRoute>,
    pub(super) revision: u64,
    pub(super) expected: NpcNavigationState,
    pub(super) terminal: Option<NavigationFrame>,
}
