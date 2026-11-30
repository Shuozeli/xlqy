use std::collections::{HashMap, VecDeque};

use crate::navigation::NavPoint;

/// One map transition trap: stepping onto `point` on `from_map` moves the
/// character to `to_map`.
#[derive(Clone, Debug, PartialEq)]
pub struct PortalLink {
    pub from_map: String,
    pub point: NavPoint,
    pub to_map: String,
    /// Needs a task state, gold or a class (the server may refuse it); a
    /// route never plans through a gated portal.
    pub gated: bool,
}

/// The static portal table of every map.
#[derive(Clone, Debug, Default)]
pub struct PortalGraph {
    links: Vec<PortalLink>,
}

impl PortalGraph {
    pub fn new(links: Vec<PortalLink>) -> Self {
        Self { links }
    }

    /// Portals leaving `map`, in table order.
    pub fn portals_on<'a>(&'a self, map: &'a str) -> impl Iterator<Item = &'a PortalLink> + 'a {
        self.links.iter().filter(move |link| link.from_map == map)
    }

    /// Every map that has or receives a portal, sorted by name.
    pub fn maps(&self) -> Vec<String> {
        let mut maps: Vec<String> = self
            .links
            .iter()
            .flat_map(|link| [link.from_map.clone(), link.to_map.clone()])
            .collect();
        maps.sort();
        maps.dedup();
        maps
    }

    /// The fewest-hop chain of unconditional portals from `from` to `to`.
    /// `Some(empty)` when already there; `None` when unreachable.
    pub fn plan(&self, from: &str, to: &str) -> Option<Vec<PortalLink>> {
        if from == to {
            return Some(Vec::new());
        }
        let mut came_from: HashMap<&str, usize> = HashMap::new();
        let mut queue = VecDeque::from([from]);
        while let Some(map) = queue.pop_front() {
            for (index, link) in self.links.iter().enumerate() {
                if link.gated || link.from_map != map || link.to_map == from {
                    continue;
                }
                if came_from.contains_key(link.to_map.as_str()) {
                    continue;
                }
                came_from.insert(link.to_map.as_str(), index);
                if link.to_map == to {
                    return Some(self.unwind(&came_from, from, to));
                }
                queue.push_back(link.to_map.as_str());
            }
        }
        None
    }

    fn unwind(&self, came_from: &HashMap<&str, usize>, from: &str, to: &str) -> Vec<PortalLink> {
        let mut hops = Vec::new();
        let mut map = to;
        while map != from {
            let link = &self.links[came_from[map]];
            hops.push(link.clone());
            map = link.from_map.as_str();
        }
        hops.reverse();
        hops
    }
}
