//! The static portal table compiled from the source map-transition traps
//! (`build_support/portal_table.rs`): 传送点 of every map and the shared
//! cross-map planner's graph, and the 传送点 list.

use std::sync::OnceLock;

use xlqy_core::navigation::{PortalGraph, PortalLink};

use super::NavTarget;
use crate::WebClient;

include!(concat!(env!("OUT_DIR"), "/portal_links.rs"));

/// Every map transition the client knows.
pub fn portal_graph() -> &'static PortalGraph {
    static GRAPH: OnceLock<PortalGraph> = OnceLock::new();
    GRAPH.get_or_init(|| {
        PortalGraph::new(
            PORTAL_LINKS
                .iter()
                .map(|&(from, x, y, to, gated)| PortalLink {
                    from_map: from.to_owned(),
                    point: (x as f32, y as f32),
                    to_map: to.to_owned(),
                    gated,
                })
                .collect(),
        )
    })
}

impl WebClient {
    /// 传送点: the current map's portals, named by their destination map.
    /// The server's markers (`SnapPortal` / `S2cEnterMap.portals`) are used
    /// when present; the static source trap table (same data) covers older
    /// servers and adds the 需条件 note the markers do not carry.
    pub fn portal_targets(&self) -> Vec<NavTarget> {
        let Some(world) = self.world() else {
            return Vec::new();
        };
        let graph = portal_graph();
        let label = |to: &str, gated: bool| {
            if gated {
                xlqy_core::tr!(fmt "{to}（需条件）")
            } else {
                to.to_owned()
            }
        };
        if !world.portals.is_empty() {
            return world
                .portals
                .iter()
                .map(|portal| {
                    let point = (portal.x as f32, portal.y as f32);
                    let gated = graph
                        .portals_on(&world.char.map)
                        .any(|link| link.to_map == portal.to && link.point == point && link.gated);
                    NavTarget {
                        name: label(&portal.to, gated),
                        point,
                        entity_id: None,
                    }
                })
                .collect();
        }
        graph
            .portals_on(&world.char.map)
            .map(|link| NavTarget {
                name: label(&link.to_map, link.gated),
                point: link.point,
                entity_id: None,
            })
            .collect()
    }
}
