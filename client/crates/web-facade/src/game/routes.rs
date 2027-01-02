//! 其他地图: browse another map's NPC table and 前往 an NPC there. The
//! shared planner (`xlqy_core::navigation::PortalGraph`) chooses the portal
//! chain; after every authoritative map change the route is planned again
//! from where the character actually is.

use xlqy_core::{project_npc_search, MapNavDigest, UiModel};

use super::{portal_graph, NavTarget};
use crate::WebClient;

/// A map whose NPC table the page loads for 其他地图.
#[derive(Debug, Default)]
pub struct BrowsedMap {
    pub(crate) name: String,
    pub(crate) resource: Option<MapNavDigest>,
}

/// A cross-map trip: reach `map`, then walk to (and talk with) `target`.
#[derive(Clone, Debug, PartialEq)]
pub struct CrossMapRoute {
    pub map: String,
    pub target: NavTarget,
    pub talk: bool,
}

impl WebClient {
    /// Maps reachable in the portal table that have a navigation file.
    pub fn known_maps(&self) -> Vec<String> {
        portal_graph()
            .maps()
            .into_iter()
            .filter(|map| super::map_asset_path(map).is_some())
            .collect()
    }

    pub fn browsed_map(&self) -> Option<&BrowsedMap> {
        self.game.browse.as_ref()
    }

    pub(crate) fn browse_map(&mut self, name: String) {
        if self.game.browse.as_ref().is_some_and(|b| b.name == name) {
            return;
        }
        self.game.browse = (!name.is_empty()).then(|| BrowsedMap {
            name,
            resource: None,
        });
        self.revision = self.revision.wrapping_add(1);
    }

    /// NPCs of the browsed map (查找NPC order).
    pub fn browse_npc_targets(&self) -> Vec<NavTarget> {
        let Some(map) = self.game.browse.as_ref().and_then(|b| b.resource.as_ref()) else {
            return Vec::new();
        };
        npc_targets(map)
    }

    /// The remaining portal chain of the active route, as map names.
    pub fn route_maps(&self) -> Vec<String> {
        let (Some(route), Some(world)) = (self.game.route.as_ref(), self.world()) else {
            return Vec::new();
        };
        portal_graph()
            .plan(&world.char.map, &route.map)
            .unwrap_or_default()
            .into_iter()
            .map(|hop| hop.to_map)
            .collect()
    }

    pub(crate) fn travel_to_browse_npc(&mut self, index: u32, talk: bool) {
        let Some(map) = self.game.browse.as_ref().map(|b| b.name.clone()) else {
            return;
        };
        let Some(target) = self.browse_npc_targets().into_iter().nth(index as usize) else {
            return;
        };
        if self.assistant_running() {
            self.game.notice(xlqy_core::tr!("挂机中，请先停止挂机再前往"));
            self.revision = self.revision.wrapping_add(1);
            return;
        }
        self.game.route = Some(CrossMapRoute { map, target, talk });
        self.continue_route();
    }

    /// Walk the next leg: a portal toward the route's map, or the final NPC.
    pub(crate) fn continue_route(&mut self) {
        let Some(route) = self.game.route.clone() else {
            return;
        };
        let Some(current) = self.world().map(|world| world.char.map.clone()) else {
            return;
        };
        match portal_graph().plan(&current, &route.map) {
            None => {
                self.game.route = None;
                let map = self.display_names.display(&route.map).to_owned();
                self.game.notice(xlqy_core::tr!("没有通往{}的路线", map));
                self.revision = self.revision.wrapping_add(1);
            }
            Some(hops) if hops.is_empty() => {
                self.game.route = None;
                self.game.talk_on_arrival = route.talk.then(|| route.target.name.clone());
                self.travel(route.target, false);
            }
            Some(hops) => {
                let hop = &hops[0];
                let target = NavTarget {
                    name: xlqy_core::tr!("传送点·{}", hop.to_map),
                    point: hop.point,
                    entity_id: None,
                };
                self.travel_leg(target);
            }
        }
    }

    /// The page fetched the browsed map's navigation file.
    pub(crate) fn on_browse_resource(&mut self, resource: MapNavDigest) -> bool {
        match self.game.browse.as_mut() {
            Some(browse) if browse.name == resource.map => {
                browse.resource = Some(resource);
                self.revision = self.revision.wrapping_add(1);
                true
            }
            _ => false,
        }
    }
}

pub(crate) fn npc_targets(map: &MapNavDigest) -> Vec<NavTarget> {
    project_npc_search(&UiModel::default(), &map.npc_placements)
        .rows
        .into_iter()
        .map(|row| NavTarget {
            name: row.name,
            point: (row.x as f32, row.y as f32),
            entity_id: None,
        })
        .collect()
}
