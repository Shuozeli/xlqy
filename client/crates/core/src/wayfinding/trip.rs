//! One walk to a place, through as many maps as it takes.
//!
//! Sans-IO: the host shows it the scene each frame and carries out its steps.

use super::hops::{self, Hop};
use super::{places, route};
use crate::navigation::{distance, NavPoint};

mod pause;
pub use pause::rest_text;

const RETRY_MS: u64 = 1_200;
const MAX_TRIES: u8 = 8;
/// Standing still at the same point this often: look for another way.
const REPLAN_TRIES: u8 = 3;
/// Getting on the mount: asked this often, with this much time for an answer.
const MAX_MOUNTS: u8 = 3;
const MAX_REPLANS: u8 = 3;
pub const MOUNT_MS: u64 = 2_500;
/// Nothing moved for so long: more than the longest rest.
const STUCK_MS: u64 = 150_000;
/// This close to a point of the route, the next one is asked for.
const TURN: f32 = 220.0;
const TALK_RETRY_MS: u64 = 6_000;
pub const MAX_TALKS: u8 = 4;
/// Close enough to look for the NPC on screen instead of walking on.
pub const NEAR_NPC: f32 = 480.0;
const ARRIVED: f32 = 96.0;
/// Somebody behind a counter: standing still this close is as near as it gets.
const BESIDE: f32 = 320.0;

/// What a trip sees each frame.
pub struct TripScene<'a> {
    pub map: &'a str,
    /// The map grid of `map` is loaded.
    pub map_ready: bool,
    pub pos: NavPoint,
    pub walking: bool,
    pub mounted: bool,
    /// A mount is worn, so that riding is worth a try.
    pub has_mount: bool,
    pub assistant_running: bool,
    /// A dialogue is open.
    pub talking: bool,
    pub life: i64,
    /// 体力, now and at most.
    pub stamina: (i64, i64),
    pub now_ms: u64,
    pub map_size: NavPoint,
    /// Whether a point can be crossed, on foot or (`true`) mounted: a mount
    /// passes over low fences.
    pub passable: &'a dyn Fn(NavPoint, bool) -> bool,
    /// The id of the person of this name who is in view and can be talked to.
    pub person: &'a dyn Fn(&str) -> Option<String>,
}

/// What a trip wants done.
#[derive(Clone, Debug, PartialEq)]
pub enum TripStep {
    Walk(NavPoint),
    /// 仙侣助手 moves the character itself.
    StopAssistant,
    Mount,
    /// 轻功 over a low fence.
    Jump(NavPoint),
    /// 打坐, until there is stamina for the next jump; [`rest_text`] says so.
    Rest,
    /// Up from 打坐.
    Stand,
    Interact(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum TripState {
    Going,
    Arrived,
    /// Over; what to tell the player.
    Ended(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Trip {
    pub map: String,
    pub point: Option<NavPoint>,
    /// Open this NPC's dialogue at the end.
    pub talk: Option<String>,
    pub label: String,
    /// The map the path below is for.
    pub on_map: String,
    /// What is left of the way across this map.
    pub path: Vec<NavPoint>,
    asked: Option<NavPoint>,
    tries: u8,
    pub talks: u8,
    mounts: u8,
    /// What is left of the jumps out of an enclosure, without a mount.
    hops: Vec<Hop>,
    /// Asked for the first of them so often.
    jumps: u8,
    /// Jumps planned anew, after one that came down elsewhere.
    replans: u8,
    /// The path ends beside the target: it stands behind a counter or a wall.
    beside: bool,
    /// Sitting, at the latest until then.
    rest: Option<pause::Rest>,
    /// Ends when the character is hit or 仙侣助手 starts (see [`Trip::careful`]).
    careful: bool,
    /// The life it had, once the trip was on its way.
    life: Option<i64>,
    /// Where it stood last, and since when.
    still: (NavPoint, u64),
    pub next_ms: u64,
    stop_assistant_ms: u64,
}

impl Trip {
    pub fn new(map: &str, point: Option<NavPoint>, talk: Option<&str>, label: &str) -> Self {
        Self {
            map: map.to_owned(),
            point,
            talk: talk.map(str::to_owned),
            label: label.to_owned(),
            on_map: String::new(),
            path: Vec::new(),
            asked: None,
            tries: 0,
            talks: 0,
            mounts: 0,
            hops: Vec::new(),
            beside: false,
            jumps: 0,
            replans: 0,
            rest: None,
            careful: false,
            life: None,
            still: ((-1.0, -1.0), 0),
            next_ms: 0,
            stop_assistant_ms: 0,
        }
    }

    /// The walk to a clicked link: it stops as soon as the character is hit,
    /// or the player starts 仙侣助手.
    pub fn careful(mut self) -> Self {
        self.careful = true;
        self
    }

    /// The maps still to cross on foot.
    pub fn maps_ahead(&self, here: &str) -> Vec<String> {
        places::portal_graph()
            .plan(here, &self.map)
            .unwrap_or_default()
            .into_iter()
            .map(|hop| hop.to_map)
            .collect()
    }

    /// Where to walk on `map`, and the ferry when that is where walking ends.
    fn target_on(&self, map: &str) -> Result<(NavPoint, Option<places::Ferry>), TripState> {
        if self.map == *map {
            return self
                .point
                .map(|point| (point, None))
                .ok_or(TripState::Arrived);
        }
        let graph = places::portal_graph();
        let mut ferry = None;
        let hops = graph.plan(map, &self.map).or_else(|| {
            ferry = places::next_ferry(map, &self.map);
            graph.plan(map, ferry?.from_map)
        });
        let Some(hops) = hops else {
            return Err(TripState::Ended(no_way(&self.map, self.point)));
        };
        if let Some(hop) = hops.first() {
            // A portal is small: try around its middle before giving up.
            const AROUND: [NavPoint; 5] = [
                (0.0, 0.0),
                (48.0, 0.0),
                (-48.0, 0.0),
                (0.0, 32.0),
                (0.0, -32.0),
            ];
            let (dx, dy) = AROUND[usize::from(self.tries) % AROUND.len()];
            return Ok(((hop.point.0 + dx, hop.point.1 + dy), None));
        }
        ferry
            .and_then(|boat| {
                let at = places::npc_places(boat.provider)
                    .into_iter()
                    .filter(|place| place.map == map)
                    .find_map(|place| place.point)?;
                Some((at, Some(boat)))
            })
            .ok_or_else(|| TripState::Ended(no_way(&self.map, self.point)))
    }

    /// One frame. After anything but `Going` the trip is over.
    pub fn step(&mut self, scene: &TripScene, steps: &mut Vec<TripStep>) -> TripState {
        if self.talk.is_some() && scene.talking {
            return TripState::Arrived;
        }
        if let Some(over) = self.disturbed(scene, steps) {
            return over;
        }
        if distance(self.still.0, scene.pos) > 1.0 || !scene.map_ready {
            self.still = (scene.pos, scene.now_ms);
        } else if scene.now_ms.saturating_sub(self.still.1) > STUCK_MS {
            return TripState::Ended(self.blocked());
        }
        if scene.assistant_running {
            if scene.now_ms >= self.stop_assistant_ms {
                self.stop_assistant_ms = scene.now_ms + 2_000;
                steps.push(TripStep::StopAssistant);
            }
            return TripState::Going;
        }
        if !scene.map_ready {
            return TripState::Going;
        }
        if self.on_map != scene.map {
            self.on_map = scene.map.to_owned();
            self.path.clear();
            self.hops.clear();
            self.tries = 0;
            self.next_ms = scene.now_ms + 500;
        }
        // Round a corner without a stop, but give an NPC time to answer.
        let turning =
            self.talks == 0 && self.path.len() > 1 && distance(scene.pos, self.path[0]) <= TURN;
        if scene.now_ms < self.next_ms && !turning {
            return TripState::Going;
        }
        let (target, ferry) = match self.target_on(scene.map) {
            Ok(target) => target,
            Err(over) => return over,
        };
        let away = distance(scene.pos, target);
        if let Some(boat) = ferry {
            if away <= NEAR_NPC {
                return TripState::Ended(crate::tr!(
                    "去{}没有步行的路，请和{}说话前往",
                    crate::i18n::display_name(&self.map),
                    crate::i18n::display_name(boat.provider)
                ));
            }
        } else if self.map == scene.map {
            if let Some(name) = self.talk.clone() {
                if away <= NEAR_NPC {
                    if let Some(id) = (scene.person)(&name) {
                        if self.talks >= MAX_TALKS {
                            return TripState::Ended(crate::tr!("{}没有回应", name));
                        }
                        self.talks += 1;
                        self.next_ms = scene.now_ms + TALK_RETRY_MS;
                        steps.push(TripStep::Interact(id));
                        return TripState::Going;
                    }
                    if self.tries >= 4 {
                        return TripState::Ended(crate::tr!("这里没有看到{}", name));
                    }
                }
            } else if away <= ARRIVED
                || (away <= BESIDE
                    && self.hops.is_empty()
                    && !scene.walking
                    && self.path.len() == 1
                    && self.asked.is_some())
            {
                return TripState::Arrived;
            }
        }
        let target = match self.next_hop(scene, steps) {
            Some(Ok(from)) => from,
            Some(Err(state)) => return state,
            None => target,
        };
        if self.path.is_empty() {
            let way = |riding: bool| {
                let passable = |point: NavPoint| (scene.passable)(point, riding);
                route::find(&passable, scene.map_size, scene.pos, target)
            };
            let Some(path) = way(scene.mounted) else {
                // 故事老人 and 月老 stand behind a low fence only a mount crosses.
                if scene.mounted || way(true).is_none() {
                    return TripState::Ended(self.blocked());
                }
                // No mount, or it did not come: jump, as everybody did before
                // the first one.
                let on_foot = !scene.has_mount || self.mounts > 0;
                // Came down elsewhere than planned: look for other jumps.
                let lost = !self.hops.is_empty();
                if on_foot && (!lost || self.replans < MAX_REPLANS) {
                    self.replans += u8::from(lost);
                    self.hops = hops::find(
                        scene.passable,
                        scene.map_size,
                        (scene.pos, target),
                        scene.stamina.1,
                    )
                    .unwrap_or_default();
                    self.jumps = 0;
                    if !self.hops.is_empty() {
                        return TripState::Going;
                    }
                }
                if !scene.has_mount || self.mounts >= MAX_MOUNTS {
                    return TripState::Ended(crate::tr!("{}：要骑上坐骑才过得去", self.label));
                }
                self.mounts += 1;
                self.next_ms = scene.now_ms + MOUNT_MS;
                steps.push(TripStep::Mount);
                return TripState::Going;
            };
            self.beside = path.last() != Some(&target);
            self.path = path;
            self.asked = None;
        }
        let mut turned = false;
        while self.path.len() > 1 && distance(scene.pos, self.path[0]) <= TURN {
            self.path.remove(0);
            self.tries = 0;
            turned = true;
        }
        if scene.walking && !turned {
            return TripState::Going;
        }
        // The last point follows the target: a portal is tried around its middle.
        let next = if self.path.len() == 1 && !self.beside {
            target
        } else {
            self.path[0]
        };
        if self.asked == Some(self.path[0]) {
            self.tries += 1;
            if self.tries > MAX_TRIES {
                return TripState::Ended(self.blocked());
            }
            if self.tries % REPLAN_TRIES == 0 && self.path.len() > 1 {
                self.path.clear();
                return TripState::Going;
            }
        }
        self.asked = Some(self.path[0]);
        self.next_ms = scene.now_ms + RETRY_MS;
        steps.push(TripStep::Walk(next));
        TripState::Going
    }

    fn blocked(&self) -> String {
        crate::tr!("{}：路走不通，请自己走一段再点一次", self.label)
    }
}

/// The plain message for a place nothing leads to.
fn no_way(map: &str, point: Option<NavPoint>) -> String {
    let map = crate::i18n::display_name(map);
    match point {
        Some(point) => {
            let (x, y) = super::links::cell_of(point);
            crate::tr!(
                "在{}[{},{}]，从这里没有步行的路，请找船夫或传送人",
                map,
                x,
                y
            )
        }
        None => crate::tr!("走不到{}：没有步行的路，请找船夫或传送人", map),
    }
}
