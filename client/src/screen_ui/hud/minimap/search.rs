//! Source `KmSmallMap::m_SearchX/m_SearchY/m_SearchPointVisible`.
//!
//! Every client auto-move entry point sets the search point and starts
//! `AutoMove` (SmallMap.cpp:605-633 `SearchNpc`, 635-658 coordinate input,
//! 677-718 `GetAutoMovePiont` for a minimap left click; TaskLog.cpp:68-76 and
//! SearchNpc.cpp/SearchTask.cpp for the task and NPC-search windows). The
//! point stays visible only while that auto-move lasts: `EndAutoMove`
//! (SmallMap.cpp:739-744) hides it when the Run stops (`AutoMove`,
//! SmallMap.cpp:730-735), on any game mouse-down that reaches the world
//! (GameMain.cpp:592-596, so an ordinary ground click never shows it), and on
//! map load (SmallMap.cpp:228-233).
//!
//! The remake's auto-move is the walker route requested by
//! `NavigateNpc`/`NavigateTaskNpc`. The search point is therefore owned while
//! the walker still runs toward that exact destination; once the route ends,
//! is replaced by another click, or the map changes, the point is cleared.

use bevy::prelude::{Resource, Vec2};

/// Same tolerance the walker uses to compare route destinations.
const SAME_POINT: f32 = 0.5;

/// What the walker is currently running toward.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RouteOwnership<'a> {
    pub map: &'a str,
    pub route_destination: Option<Vec2>,
    /// A destination deferred until the current Run reaches its next waypoint.
    pub pending_destination: Option<Vec2>,
}

impl<'a> RouteOwnership<'a> {
    pub(crate) fn of(walker: &'a crate::Walker) -> Self {
        Self {
            map: &walker.last_map,
            route_destination: walker.route_destination,
            pending_destination: walker.pending_source_destination,
        }
    }

    fn runs_toward(&self, point: Vec2) -> bool {
        [self.route_destination, self.pending_destination]
            .into_iter()
            .flatten()
            .any(|destination| destination.distance(point) <= SAME_POINT)
    }
}

#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct MinimapSearch {
    target: Option<Vec2>,
    map: String,
    /// A trip walks to the target from corner to corner: no single route ends
    /// there until the last one.
    pub(crate) on_trip: bool,
}

impl MinimapSearch {
    /// `m_SearchX/Y = target; m_SearchPointVisible = true` followed by
    /// `AutoMove(true)`. Call after the walker route has been requested.
    pub(crate) fn begin(&mut self, target: Vec2, map: &str) {
        self.target = Some(target);
        self.map = map.to_owned();
    }

    /// The world point to mark on the minimap, while its auto-move lasts.
    pub(crate) fn visible(&self, route: RouteOwnership<'_>) -> Option<Vec2> {
        self.target
            .filter(|target| self.map == route.map && (self.on_trip || route.runs_toward(*target)))
    }

    /// `EndAutoMove`: forget the point once its auto-move has ended, so a
    /// later unrelated route to the same cell does not resurrect it.
    pub(crate) fn settle(&mut self, route: RouteOwnership<'_>) {
        if self.visible(route).is_none() {
            self.target = None;
        }
    }
}
