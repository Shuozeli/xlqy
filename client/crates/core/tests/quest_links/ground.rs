//! The maps as the client walks them: obstacles and portals from `data/`.

use std::collections::HashMap;

use serde_json::Value;
use xlqy_core::jump::{check_jump, JumpPose, JumpRequest};
use xlqy_core::navigation::source_path::{find_source_path, ObstacleClass, SourceObstacleGrid};
use xlqy_core::navigation::{distance, NavPoint};
use xlqy_core::wayfinding::places::Here;
use xlqy_core::wayfinding::{Destination, LinkTarget, Trip, TripScene, TripState, TripStep};

use super::mentions::{data, read_json};

const CELL: (f32, f32) = (64.0, 32.0);
const LOW: u16 = 65_534;
const WALL: u16 = 65_535;

struct Map {
    cols: usize,
    rows: usize,
    cells: Vec<u16>,
    /// The same cells for the game's own path finder.
    grid: SourceObstacleGrid,
}

impl Map {
    fn passable(&self, (x, y): NavPoint, riding: bool) -> bool {
        if x < 0.0 || y < 0.0 {
            return false;
        }
        let (col, row) = ((x / CELL.0) as usize, (y / CELL.1) as usize);
        col < self.cols
            && row < self.rows
            && match self.cells[row * self.cols + col] {
                WALL => false,
                LOW => riding,
                _ => true,
            }
    }

    /// Where the game's own path finder takes a run; `None` when it says
    /// 「无法到达目标位置」.
    fn run(&self, from: NavPoint, to: NavPoint, riding: bool) -> Option<NavPoint> {
        let whole = |(x, y): NavPoint| (x as u16, y as u16);
        if whole(from) == whole(to) {
            return Some(from);
        }
        let path = find_source_path(&self.grid, whole(from), whole(to), riding)?;
        Some((f32::from(path.effective_end.0), f32::from(path.effective_end.1)))
    }
}

struct Portal {
    quad: Vec<NavPoint>,
    to: String,
    at: NavPoint,
}

pub struct Ground {
    maps: HashMap<String, Map>,
    portals: HashMap<String, Vec<Portal>>,
    /// Whether the character has a mount to ride.
    pub mounts: bool,
}

#[derive(Clone, Debug)]
pub enum Outcome {
    Arrived { hops: usize },
    /// Walked to the boatman; what was said there.
    Ferry(String),
    /// Nothing to walk to; what was said instead.
    Said(String),
    /// Said that no way leads to this map.
    NoWay(String),
    Lost(String),
}

impl Outcome {
    /// What the player reads at the end, or what went wrong.
    pub fn told(&self) -> &str {
        match self {
            Self::Arrived { .. } => "",
            Self::Ferry(text) | Self::Said(text) | Self::NoWay(text) | Self::Lost(text) => text,
        }
    }
}

fn number(value: &Value) -> f32 {
    value.as_f64().expect("a number") as f32
}

impl Ground {
    pub fn load() -> Self {
        let mut maps = HashMap::new();
        for map in read_json("maps/obstacles/catalogue.json")["maps"].as_array().unwrap() {
            let bytes = std::fs::read(data().join("maps").join(map["file"].as_str().unwrap()))
                .expect("an obstacle grid");
            let (cols, rows) =
                (map["cols"].as_u64().unwrap() as usize, map["rows"].as_u64().unwrap() as usize);
            let cells: Vec<u16> = bytes
                .chunks_exact(2)
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .collect();
            let classes = cells
                .iter()
                .map(|cell| match *cell {
                    WALL => ObstacleClass::MapObstacle,
                    LOW => ObstacleClass::LowObstacle,
                    _ => ObstacleClass::Passable,
                })
                .collect();
            let grid = SourceObstacleGrid::from_classes(cols, rows, classes).expect("a grid");
            let name = map["name"].as_str().unwrap().to_owned();
            maps.insert(name, Map { cols, rows, cells, grid });
        }
        let mut portals: HashMap<String, Vec<Portal>> = HashMap::new();
        for region in read_json("maps/interactions/catalogue.json")["regions"].as_array().unwrap() {
            let to = &region["destination"];
            if region["action_kind"] != "transition" || to["map"].is_null() {
                continue;
            }
            portals.entry(region["map"].as_str().unwrap().to_owned()).or_default().push(Portal {
                quad: region["quad"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|point| (number(&point[0]), number(&point[1])))
                    .collect(),
                to: to["map"].as_str().unwrap().to_owned(),
                at: (number(&to["x"]), number(&to["y"])),
            });
        }
        Self { maps, portals, mounts: true }
    }

    /// One click on the link, walked to its end.
    pub fn walk(&self, link: &LinkTarget, from: Here) -> Outcome {
        let (map, point) = match link.destination(from, None) {
            Destination::Say(text) => return Outcome::Said(text),
            Destination::Walk { map, point, .. } => (map, point),
        };
        let mut trip = Trip::new(&map, point, None, "walk").careful();
        let (mut here, mut pos) = (from.map.to_owned(), from.pos);
        let (mut mounted, mut hops) = (false, 0);
        let mut steps = Vec::new();
        // A portal carries whoever walks into it, not whoever comes out of it.
        let mut came = None;
        for frame in 0..4_000_u64 {
            let Some(ground) = self.maps.get(&here) else {
                return Outcome::Lost(format!("no obstacle grid of {here}"));
            };
            let passable = |at: NavPoint, riding: bool| ground.passable(at, riding);
            let state = trip.step(
                &TripScene {
                    map: &here,
                    map_ready: true,
                    pos,
                    walking: false,
                    mounted,
                    has_mount: self.mounts,
                    assistant_running: false,
                    talking: false,
                    life: 100,
                    stamina: (70, 70),
                    now_ms: frame * 2_000,
                    map_size: (ground.cols as f32 * CELL.0, ground.rows as f32 * CELL.1),
                    passable: &passable,
                    person: &|_| None,
                },
                &mut steps,
            );
            match state {
                TripState::Arrived => return self.stands_there(&here, pos, &map, point, hops),
                TripState::Ended(text) if text.contains("说话前往") => return Outcome::Ferry(text),
                TripState::Ended(text) if text.contains("没有步行的路") => {
                    return Outcome::NoWay(map);
                }
                TripState::Ended(text) => {
                    return Outcome::Lost(format!("{here} {pos:?}: {text}"));
                }
                TripState::Going => {}
            }
            for step in steps.drain(..) {
                match step {
                    TripStep::Walk(to) => {
                        pos = ground.run(pos, to, mounted).unwrap_or(pos);
                        came = None;
                    }
                    TripStep::Mount => mounted = true,
                    TripStep::Jump(to) => {
                        let whole = |(x, y): NavPoint| (x as i32, y as i32);
                        let jump = JumpRequest {
                            from: whole(pos),
                            dest: whole(to),
                            pose: JumpPose::StandOrRun,
                            cooling_down: false,
                            mounted: false,
                            rooted: false,
                            stunned: false,
                            thew: 70,
                        };
                        let class = |x, y| ground.grid.cell(x as isize / 64, y as isize / 32);
                        let flight = check_jump(&jump, |x, y| {
                            class(x, y).unwrap_or(ObstacleClass::MapObstacle)
                        })
                        .expect("a jump the game allows");
                        let (x, y) = flight.landing();
                        pos = (x as f32, y as f32);
                        assert!(ground.passable(pos, false), "{pos:?} is on a fence");
                        came = None;
                    }
                    TripStep::Rest | TripStep::Stand => {}
                    TripStep::StopAssistant | TripStep::Interact(_) => unreachable!("{step:?}"),
                }
            }
            if let Some(portal) = self
                .portals
                .get(&here)
                .into_iter()
                .flatten()
                .find(|portal| came.is_none() && inside(&portal.quad, pos))
            {
                here.clone_from(&portal.to);
                pos = portal.at;
                came = Some(());
                hops += 1;
            }
        }
        Outcome::Lost(format!("still walking on {here} at {pos:?}"))
    }

    fn stands_there(
        &self,
        here: &str,
        pos: NavPoint,
        map: &str,
        point: Option<NavPoint>,
        hops: usize,
    ) -> Outcome {
        let away = point.map_or(0.0, |point| distance(point, pos));
        if here != map || away > 320.0 {
            return Outcome::Lost(format!("ended on {here}, {away} from the target"));
        }
        Outcome::Arrived { hops }
    }
}

fn inside(quad: &[NavPoint], (x, y): NavPoint) -> bool {
    let sides: Vec<bool> = (0..quad.len())
        .map(|index| {
            let (a, b) = (quad[index], quad[(index + 1) % quad.len()]);
            (b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0) >= 0.0
        })
        .collect();
    sides.iter().all(|side| *side) || sides.iter().all(|side| !*side)
}
