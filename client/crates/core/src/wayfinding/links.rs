//! The words of a quest text that lead somewhere: people, monsters, maps and
//! `[x,y]` cells. The player clicks what the text names, not a line below it.
//!
//! The source scripts mark most names by a colour only and list few of them as
//! the step's people, so the text itself is read here.

use super::places::{self, Here, Place};
use super::words::{glyphs, runs, scan, Hit, Index, Word, WordKind};
use crate::i18n;
use crate::navigation::{distance, NavPoint};

/// A `[x,y]` in a text and the person it is about may differ by this much.
pub const CELL_TOLERANCE: i32 = 3;
/// Shown cells are this many world pixels wide and high.
const CELL: (i32, i32) = (128, 64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LinkKind {
    Person,
    Monster,
    Map,
    /// A `[x,y]` that belongs to no person or monster.
    Cell,
}

/// What a linked word means. The place is looked up when it is clicked: the
/// nearest of several namesakes depends on where the character stands.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct LinkTarget {
    pub kind: LinkKind,
    /// The game's name of the person, monster or map; empty for a bare cell.
    pub name: String,
    /// The map the quest means; `None`: any.
    pub map: Option<String>,
    pub cell: Option<(i32, i32)>,
}

/// A piece of a text line in one colour that is one link or none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextRun {
    pub text: String,
    /// The colour of the source markup.
    pub color: Option<[u8; 3]>,
    pub link: Option<LinkTarget>,
}

/// What a click leads to.
#[derive(Clone, Debug, PartialEq)]
pub enum Destination {
    /// `name` is empty for a map or a bare cell.
    Walk { map: String, point: Option<NavPoint>, name: String },
    /// Nowhere to walk; what to tell the player.
    Say(String),
}

/// The quest a text belongs to.
#[derive(Clone, Copy, Debug, Default)]
pub struct QuestText<'a> {
    pub quest: &'a str,
    /// The step's people, joined with `、`.
    pub npc: &'a str,
    pub requirement: &'a str,
    pub description: &'a str,
}

/// The cell the game shows for a world point.
pub fn cell_of(point: NavPoint) -> (i32, i32) {
    (point.0 as i32 / CELL.0, point.1 as i32 / CELL.1)
}

/// The middle of a shown cell.
pub fn cell_centre((x, y): (i32, i32)) -> NavPoint {
    ((x * CELL.0 + CELL.0 / 2) as f32, (y * CELL.1 + CELL.1 / 2) as f32)
}

impl<'a> QuestText<'a> {
    /// 任务要求, line by line.
    pub fn requirement_lines(&self) -> Vec<Vec<TextRun>> {
        self.lines(self.requirement, true)
    }

    /// 描述, line by line.
    pub fn description_lines(&self) -> Vec<Vec<TextRun>> {
        self.lines(self.description, false)
    }

    /// The step's own people by name, with where to find those who are known.
    pub fn named(&self) -> Vec<(&'a str, Option<LinkTarget>)> {
        let npc: &'a str = self.npc;
        npc.split('、')
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(|name| (name, self.objective(name)))
            .collect()
    }

    /// The step's people, then everybody and everything else the requirement
    /// names, each once: the big buttons of the phone.
    pub fn people(&self) -> Vec<LinkTarget> {
        let mut found: Vec<LinkTarget> =
            self.named().into_iter().filter_map(|(_, link)| link).collect();
        for run in self.requirement_lines().into_iter().flatten() {
            let somebody =
                run.link.filter(|link| matches!(link.kind, LinkKind::Person | LinkKind::Monster));
            if let Some(link) = somebody {
                if !found.iter().any(|known| known.name == link.name) {
                    found.push(link);
                }
            }
        }
        found
    }

    /// Every place the quest leads to, each once: its people first, then what
    /// else the texts name. The phone sends the position in this list back.
    pub fn links(&self) -> Vec<LinkTarget> {
        let mut found = self.people();
        let lines = self.requirement_lines().into_iter().chain(self.description_lines());
        for link in lines.flatten().filter_map(|run| run.link) {
            if !found.contains(&link) {
                found.push(link);
            }
        }
        found
    }

    /// An objective's name, when it is a person or monster to go to.
    pub fn objective(&self, name: &str) -> Option<LinkTarget> {
        let word = Index::active().exact(name).filter(|word| word.is_somebody())?;
        Some(self.target(word, None, &[]))
    }

    fn lines(&self, text: &str, requirement: bool) -> Vec<Vec<TextRun>> {
        let index = Index::active();
        let glyphs = glyphs(text);
        let hits = scan(&index, &glyphs);
        // A short common name in the story (「渔翁」) is a link when the step is
        // about that person.
        let about = |name: &str| {
            self.npc.split('、').any(|npc| npc.trim() == name)
                || (!requirement && {
                    let glyphs = self::glyphs(self.requirement);
                    scan(&index, &glyphs).iter().any(|hit| hit.word.name == name)
                })
        };
        let wanted: Vec<&Hit> = hits
            .iter()
            .filter(|hit| match hit.word.kind {
                WordKind::Thing => false,
                WordKind::Cell => true,
                _ if hit.coloured || hit.cell.is_some() || hit.long => true,
                WordKind::Map => !hit.word.name.starts_with(['天', '地']),
                _ => requirement || about(hit.word.name),
            })
            .collect();
        let mut maps: Vec<&str> = Vec::new();
        let mut links = Vec::new();
        for hit in &wanted {
            links.push((hit.start, hit.end, self.target(hit.word, hit.cell, &maps)));
            if hit.word.kind == WordKind::Map {
                maps.push(hit.word.name);
            }
        }
        runs(&glyphs, &links)
    }

    /// `maps`: the maps the text named before this word.
    fn target(&self, word: Word, cell: Option<(i32, i32)>, maps: &[&str]) -> LinkTarget {
        let (kind, name) = match word.kind {
            WordKind::Person => (LinkKind::Person, word.name),
            WordKind::Monster => (LinkKind::Monster, word.name),
            WordKind::Map if cell.is_none() => (LinkKind::Map, word.name),
            _ => (LinkKind::Cell, ""),
        };
        let map = match kind {
            LinkKind::Map => Some(word.name.to_owned()),
            LinkKind::Cell if word.kind == WordKind::Map => Some(word.name.to_owned()),
            LinkKind::Cell => {
                maps.last().map(|map| (*map).to_owned()).or_else(|| self.maps().pop())
            }
            LinkKind::Person | LinkKind::Monster => self.map_of(name, maps),
        };
        LinkTarget { kind, name: name.to_owned(), map, cell }
    }

    /// Which map a person or monster is meant on, when there is a choice.
    fn map_of(&self, name: &str, before: &[&str]) -> Option<String> {
        let mut at: Vec<String> = all_places(name).into_iter().map(|place| place.map).collect();
        at.dedup();
        let is_there = |map: &str| at.iter().any(|known| known == map);
        if let [only] = at.as_slice() {
            return Some(only.clone());
        }
        let quest = self.quest.trim();
        let mut meant = places::QUEST_MAPS.iter().filter(|row| row.0 == quest && row.1 == name);
        if let (Some(row), None) = (meant.next(), meant.next()) {
            return Some(row.2.to_owned());
        }
        before
            .iter()
            .rev()
            .find(|map| is_there(map))
            .map(|map| (*map).to_owned())
            .or_else(|| self.maps().into_iter().find(|map| is_there(map)))
    }

    /// The maps the quest names, in reading order.
    fn maps(&self) -> Vec<String> {
        let index = Index::active();
        [self.requirement, self.description]
            .iter()
            .flat_map(|text| {
                scan(&index, &glyphs(text))
                    .into_iter()
                    .filter(|hit| hit.word.kind == WordKind::Map)
                    .map(|hit| hit.word.name.to_owned())
                    .collect::<Vec<_>>()
            })
            .collect()
    }
}

fn all_places(name: &str) -> Vec<Place> {
    let mut found = places::npc_places(name);
    found.extend(places::monster_places(name));
    found
}

impl LinkTarget {
    /// The places this may mean, only those on the map meant when it is known.
    pub fn places(&self) -> Vec<Place> {
        match self.kind {
            LinkKind::Map => {
                self.map.iter().map(|map| Place { map: map.clone(), point: None }).collect()
            }
            LinkKind::Cell => {
                let point = self.cell.map(cell_centre);
                self.map.iter().map(|map| Place { map: map.clone(), point }).collect()
            }
            LinkKind::Person | LinkKind::Monster => {
                let mut found = all_places(&self.name);
                if let Some(map) = &self.map {
                    if found.iter().any(|place| place.map == *map) {
                        found.retain(|place| place.map == *map);
                    }
                }
                if let Some(cell) = self.cell {
                    let at = cell_centre(cell);
                    let near = |place: &Place| {
                        place.point.map_or(f32::MAX, |point| distance(point, at)) as u32
                    };
                    if let Some(best) = found.iter().map(near).min() {
                        found.retain(|place| near(place) == best);
                    }
                }
                found
            }
        }
    }

    /// The place to go from `here`: on this map the closest, else the one the
    /// fewest maps away.
    pub fn place(&self, here: Here) -> Option<Place> {
        if self.kind == LinkKind::Cell && self.map.is_none() {
            return Some(Place { map: here.map.to_owned(), point: self.cell.map(cell_centre) });
        }
        places::closest(here, self.places())
    }

    /// Where a click leads. `seen`: where the nearest one of this name in view
    /// stands.
    pub fn destination(&self, here: Here, seen: Option<NavPoint>) -> Destination {
        let walk = |map: String, point| Destination::Walk { map, point, name: self.name.clone() };
        let Some(place) = self.place(here) else {
            return match seen {
                Some(point) => walk(here.map.to_owned(), Some(point)),
                None => Destination::Say(crate::tr!("走不到{}那里", self.shown())),
            };
        };
        if place.map == here.map && place.point.is_none() {
            return match (self.kind, seen) {
                (LinkKind::Map, _) => {
                    Destination::Say(crate::tr!("你已经在{}了", i18n::display_name(&place.map)))
                }
                (_, Some(point)) => walk(place.map, Some(point)),
                (_, None) => Destination::Say(crate::tr!(
                    "{}在{}四处走动，请在附近找找",
                    self.shown(),
                    i18n::display_name(&place.map)
                )),
            };
        }
        walk(place.map, place.point)
    }

    /// Name and place, as the line below the text shows them: `韩闯[30,143]`
    /// on this map, `韩闯（江陵府[92,198]）` on another.
    pub fn place_text(&self, here: Here) -> String {
        let Some(place) = self.place(here) else {
            return String::new();
        };
        let cell = place.point.map(cell_of);
        let map = i18n::display_name(&place.map);
        match cell {
            Some((x, y)) if place.map == here.map => format!("[{x},{y}]"),
            Some((x, y)) => crate::tr!("（{}[{},{}]）", map, x, y),
            None if place.map == here.map => String::new(),
            None => crate::tr!("（{}）", map),
        }
    }

    /// What it is called on screen.
    pub fn shown(&self) -> String {
        match (&self.map, self.cell) {
            (_, _) if !self.name.is_empty() => i18n::display_name(&self.name),
            (Some(map), Some((x, y))) => format!("{}[{x},{y}]", i18n::display_name(map)),
            (None, Some((x, y))) => format!("[{x},{y}]"),
            (_, None) => String::new(),
        }
    }
}

impl Destination {
    /// The status line of the walk.
    pub fn label(&self) -> String {
        match self {
            Self::Say(text) => text.clone(),
            Self::Walk { map, name, point } => {
                let map = i18n::display_name(map);
                match (name.is_empty(), point) {
                    (false, _) => crate::tr!("前往{}找{}", map, i18n::display_name(name)),
                    (true, Some(point)) => {
                        let (x, y) = cell_of(*point);
                        crate::tr!("前往{}[{},{}]", map, x, y)
                    }
                    (true, None) => crate::tr!("前往{}", map),
                }
            }
        }
    }
}
