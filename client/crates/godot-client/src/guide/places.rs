//! Where things are: NPCs, monsters and quest materials by map, and the
//! walking route between maps.

use std::sync::OnceLock;

use xlqy_core::navigation::{PortalGraph, PortalLink};

include!(concat!(env!("OUT_DIR"), "/guide_places.rs"));

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub map: String,
    /// `None`: anywhere on the map (a monster that lives all over it).
    pub point: Option<(f32, f32)>,
}

/// How an objective is met.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    /// The monster or gathering node to look for.
    pub name: String,
    pub gather: bool,
    /// 捕捉: wanted alive.
    pub catch: bool,
}

pub fn portal_graph() -> &'static PortalGraph {
    static GRAPH: OnceLock<PortalGraph> = OnceLock::new();
    GRAPH.get_or_init(|| {
        PortalGraph::new(
            PORTALS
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

fn places(table: &[(&str, &str, i32, i32)], name: &str) -> Vec<Place> {
    table
        .iter()
        .filter(|row| row.0 == name)
        .map(|&(_, map, x, y)| Place {
            map: map.to_owned(),
            point: (x >= 0 && y >= 0).then_some((x as f32, y as f32)),
        })
        .collect()
}

pub fn npc_places(name: &str) -> Vec<Place> {
    places(NPC_PLACES, name)
}

pub fn monster_places(name: &str) -> Vec<Place> {
    places(MONSTER_PLACES, name)
}

/// The monsters or nodes that give `target`; `target` may be the monster itself.
pub fn sources(target: &str) -> Vec<Source> {
    if MONSTER_PLACES.iter().any(|row| row.0 == target) {
        return vec![Source { name: target.to_owned(), gather: GATHER_NODES.contains(&target), catch: false }];
    }
    ITEM_SOURCES
        .iter()
        .filter(|row| row.0 == target)
        .map(|&(_, from, gather)| Source { name: from.to_owned(), gather, catch: false })
        .collect()
}

/// Where the character is.
#[derive(Clone, Copy, Debug)]
pub struct Here<'a> {
    pub map: &'a str,
    pub pos: (f32, f32),
}

/// The place to go: one whose map the quest text names, else the fewest maps
/// away, then the closest on this map. `None` when none can be walked to.
pub fn nearest(here: Here, places: Vec<Place>, hint: &str) -> Option<Place> {
    places
        .into_iter()
        .filter_map(|place| {
            let hops = portal_graph().plan(here.map, &place.map)?.len();
            let away = match place.point {
                Some((x, y)) if hops == 0 => (x - here.pos.0).hypot(y - here.pos.1) as u32,
                _ => 0,
            };
            Some(((!hint.contains(place.map.as_str()), hops, away), place))
        })
        .min_by_key(|(key, _)| *key)
        .map(|(_, place)| place)
}

/// World search for the map page: name, map, point and whether it is an NPC.
pub fn search(text: &str, limit: usize) -> Vec<(&'static str, &'static str, i32, i32, bool)> {
    let text = text.trim();
    if text.is_empty() {
        return Vec::new();
    }
    let mut last = ("", "");
    NPC_PLACES
        .iter()
        .map(|row| (row, true))
        .chain(MONSTER_PLACES.iter().map(|row| (row, false)))
        .filter(|(row, _)| row.0.contains(text) || row.1.contains(text))
        // Same name on the same map: one row is enough.
        .filter(move |(row, _)| std::mem::replace(&mut last, (row.0, row.1)) != (row.0, row.1))
        .map(|(&(name, map, x, y), npc)| (name, map, x, y, npc))
        .take(limit)
        .collect()
}

/// No wandering monsters live here.
pub fn in_city(map: &str, (x, y): (f32, f32)) -> bool {
    CITIES.iter().filter(|city| city.0 == map).any(|(_, corners)| {
        (0..4).all(|index| {
            let (from, to) = (corners[index], corners[(index + 1) % 4]);
            (to.0 - from.0) * (y - from.1) - (to.1 - from.1) * (x - from.0) <= 0.0
        })
    })
}

/// The NPCs a quest text sends the player to, in the order of the text: names
/// marked by a colour or by a `[x,y]`, and unmarked names of at least `plain`
/// characters.
pub fn npcs_in_text(text: &str, plain: usize) -> Vec<&'static str> {
    let mut found: Vec<(usize, &'static str)> = Vec::new();
    let mut last = "";
    for &(name, ..) in NPC_PLACES {
        if std::mem::replace(&mut last, name) == name {
            continue;
        }
        let at = text.match_indices(name).map(|(at, _)| at).find(|at| {
            let after = &text[at + name.len()..];
            ["[", "［", "</color>"].iter().any(|mark| after.starts_with(mark))
                || name.chars().count() >= plain
        });
        found.extend(at.map(|at| (at, name)));
    }
    // 老伯 inside 冯老伯 is not a second person.
    let inside = |&(at, name): &(usize, &str)| {
        found.iter().any(|&(other, longer)| {
            longer.len() > name.len() && other <= at && at + name.len() <= other + longer.len()
        })
    };
    let mut names: Vec<_> = found.iter().copied().filter(|hit| !inside(hit)).collect();
    names.sort_unstable();
    names.into_iter().map(|(_, name)| name).collect()
}
