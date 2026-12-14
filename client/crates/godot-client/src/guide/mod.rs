//! 自动寻路 and 自动任务 on the phone.
//!
//! A trip walks to an NPC, a monster or a map, through as many maps as it
//! takes, and opens the NPC's dialogue. 自动任务 strings trips together for one
//! quest: it turns the dialogue pages, starts 仙侣助手 where the quest's
//! monsters live, and goes back when the goals are met.
//!
//! Everything goes through commands the player could give; the server needs no
//! support for it. It never spends money and never picks between real answers:
//! then it waits for the player. Moving the stick stops it.

pub mod commands;
mod goal;
pub mod places;
mod quest;
mod route;

use glam::Vec2;
use xlqy_core::{Quest, WorldSnapshot};

use goal::{here, hunt_trip, next_goal, visit_trip, Goal};
use quest::QuestRun;

const RETRY_MS: u64 = 1_200;
const MAX_TRIES: u8 = 8;
/// Standing still at the same point this often: look for another way.
const REPLAN_TRIES: u8 = 3;
/// Getting on the horse: asked this often, with this much time for an answer.
const MAX_MOUNTS: u8 = 3;
const MOUNT_MS: u64 = 2_500;
/// This close to a point of the route, the next one is asked for.
const TURN: f32 = 220.0;
const TALK_RETRY_MS: u64 = 6_000;
const MAX_TALKS: u8 = 4;
/// Close enough to look for the NPC on screen instead of walking on.
const NEAR_NPC: f32 = 480.0;
const ARRIVED: f32 = 96.0;
/// Monsters that live all over a map are looked for point by point.
const SEARCH_STEP: f32 = 1_600.0;

/// 捕捉宠物. The server only casts what is on the quick bar.
pub const CATCH_SKILL: &str = "生活/捕捉";

/// What the guide sees each frame.
pub struct Scene<'a> {
    pub world: &'a WorldSnapshot,
    /// The map grid of `world.char.map` is loaded.
    pub map_ready: bool,
    pub pos: Vec2,
    pub walking: bool,
    pub assistant_running: bool,
    pub now_ms: u64,
    pub map_size: Vec2,
    /// Whether a point can be crossed, on foot or (`true`) mounted: a horse
    /// steps over low fences.
    pub passable: &'a dyn Fn(Vec2, bool) -> bool,
}

impl Scene<'_> {
    /// The nearest living one in view.
    /// Less than half the life left.
    fn weak(&self) -> bool {
        let [life, full] = self.world.char.life;
        life * 2 < full
    }

    fn visible(&self, name: &str) -> Option<Vec2> {
        self.nearest(name).map(|(_, at)| at)
    }

    fn nearest(&self, name: &str) -> Option<(&str, Vec2)> {
        self.world
            .entities
            .iter()
            .filter(|entity| entity.name == name && entity.state != 8 && entity.kind != "corpse")
            .map(|entity| (entity.id.as_str(), Vec2::new(entity.x as f32, entity.y as f32)))
            .min_by(|a, b| a.1.distance(self.pos).total_cmp(&b.1.distance(self.pos)))
    }

    /// The nearest point of the map not looked at yet, outside the city.
    fn search_point(&self, seen: &[Vec2]) -> Option<Vec2> {
        let count = |length: f32| (length / SEARCH_STEP).ceil().max(0.0) as u32;
        (0..count(self.map_size.x))
            .flat_map(|column| (0..count(self.map_size.y)).map(move |row| (column, row)))
            .map(|(column, row)| Vec2::new(column as f32 + 0.5, row as f32 + 0.5) * SEARCH_STEP)
            .filter(|point| point.x < self.map_size.x && point.y < self.map_size.y)
            .filter(|point| !seen.contains(point) && (self.passable)(*point, false))
            .filter(|point| !places::in_city(&self.world.char.map, (point.x, point.y)))
            .min_by(|a, b| a.distance(self.pos).total_cmp(&b.distance(self.pos)))
    }
}

/// What the guide wants done.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Walk(Vec2),
    /// 捕捉宠物 on the animal standing here.
    Catch { id: String, at: Vec2 },
    Command { verb: &'static str, arg: String, a: i32 },
    Notice(String),
}

impl Step {
    fn command(verb: &'static str, arg: &str, a: i32) -> Self {
        Self::Command { verb, arg: arg.to_owned(), a }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Trip {
    pub map: String,
    pub point: Option<Vec2>,
    /// Open this NPC's dialogue at the end.
    pub talk: Option<String>,
    pub label: String,
    on_map: String,
    /// What is left of the way across this map.
    path: Vec<Vec2>,
    asked: Option<Vec2>,
    tries: u8,
    talks: u8,
    mounts: u8,
    next_ms: u64,
}

impl Trip {
    pub fn new(map: &str, point: Option<Vec2>, talk: Option<&str>, label: &str) -> Self {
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
            next_ms: 0,
        }
    }
}

enum TripState {
    Going,
    Arrived,
    Failed(String),
}

/// The one guide of the running character.
#[derive(Default)]
pub struct Guide {
    trip: Option<Trip>,
    quest: Option<QuestRun>,
    status: String,
    waiting: bool,
    page: (String, u64, u32),
    stop_assistant_ms: u64,
    /// People the last talk mentioned, the latest at the end.
    told: Vec<&'static str>,
    /// The quest the HUD shows (the last one guided or picked).
    pub tracked: Option<String>,
    /// 全世界 search text of the map page.
    pub search: String,
}

impl Guide {
    pub fn active(&self) -> bool {
        self.trip.is_some() || self.quest.is_some()
    }

    /// The quest for the HUD: the guided one, the picked one, else the first
    /// one in progress that says what to do.
    pub fn shown_quest<'a>(&self, world: &'a WorldSnapshot) -> Option<(usize, &'a Quest)> {
        let going = || world.quests.iter().enumerate().filter(|(_, quest)| quest.status == "进行中");
        let id = self.quest_id().or(self.tracked.as_deref());
        going()
            .find(|(_, quest)| Some(quest.id.as_str()) == id)
            .or_else(|| {
                going()
                    .filter(|(_, quest)| !quest.activity)
                    // 序言 has nothing left to do; the quest after it does.
                    .min_by_key(|(_, quest)| quest.npc.is_empty() && quest.objectives.is_empty())
            })
    }

    pub fn quest_id(&self) -> Option<&str> {
        self.quest.as_ref().map(|run| run.id.as_str())
    }

    pub fn status(&self) -> &str {
        &self.status
    }

    pub fn waiting(&self) -> bool {
        self.waiting
    }

    /// The maps still to cross.
    pub fn route(&self, here: &str) -> Vec<String> {
        let Some(trip) = &self.trip else {
            return Vec::new();
        };
        places::portal_graph()
            .plan(here, &trip.map)
            .unwrap_or_default()
            .into_iter()
            .map(|hop| hop.to_map)
            .collect()
    }

    pub fn start_trip(&mut self, trip: Trip) {
        self.clear();
        self.status = trip.label.clone();
        self.trip = Some(trip);
    }

    pub fn start_quest(&mut self, quest: &Quest, world: &WorldSnapshot, now_ms: u64) {
        self.clear();
        self.tracked = Some(quest.id.clone());
        self.quest = Some(QuestRun::new(quest, world, now_ms));
    }

    /// Only the next place of a quest, without 自动任务.
    pub fn start_quest_trip(
        &mut self,
        quest: &Quest,
        world: &WorldSnapshot,
        pos: Vec2,
    ) -> Result<(), String> {
        let trip = match next_goal(quest, here(world, pos), &[]) {
            Goal::Hunt { source, place, .. } => hunt_trip(&source, place),
            Goal::Visit { npc, place } => visit_trip(&npc, place),
            Goal::Player(why) => return Err(why),
        };
        self.start_trip(trip);
        self.tracked = Some(quest.id.clone());
        Ok(())
    }

    fn clear(&mut self) {
        self.trip = None;
        self.quest = None;
        self.waiting = false;
        self.told.clear();
        self.status.clear();
    }

    /// Stop everything. A 仙侣助手 run the guide started ends with it.
    pub fn stop(&mut self) -> Vec<Step> {
        let ours = self.quest.as_ref().is_some_and(|run| run.started_assistant);
        self.clear();
        if ours {
            vec![Step::command("assistant_run", "", 0)]
        } else {
            Vec::new()
        }
    }

    /// The player took over (stick, map tap). While the guide waits for the
    /// player, moving is what it waits for.
    pub fn interrupt(&mut self) -> Vec<Step> {
        if !self.active() || self.waiting {
            return Vec::new();
        }
        let mut steps = self.stop();
        steps.push(Step::Notice(xlqy_core::tr!("已停止自动寻路").into()));
        steps
    }

    pub fn tick(&mut self, scene: &Scene) -> Vec<Step> {
        let mut steps = Vec::new();
        if !self.active() {
            return steps;
        }
        if scene.world.char.dead {
            steps = self.stop();
            steps.push(Step::Notice(xlqy_core::tr!("你倒下了，自动寻路已停止").into()));
            return steps;
        }
        if self.quest.is_some() {
            self.tick_quest(scene, &mut steps);
        } else {
            match self.step_trip(scene, &mut steps) {
                TripState::Going => {}
                TripState::Arrived => self.clear(),
                TripState::Failed(why) => {
                    self.clear();
                    steps.push(Step::Notice(why));
                }
            }
        }
        steps
    }

    fn step_trip(&mut self, scene: &Scene, steps: &mut Vec<Step>) -> TripState {
        let Some(trip) = self.trip.as_mut() else {
            return TripState::Arrived;
        };
        if trip.talk.is_some() && scene.world.convo.is_some() {
            return TripState::Arrived;
        }
        if scene.assistant_running {
            // 仙侣助手 moves the character itself.
            if scene.now_ms >= self.stop_assistant_ms {
                self.stop_assistant_ms = scene.now_ms + 2_000;
                steps.push(Step::command("assistant_run", "", 0));
            }
            return TripState::Going;
        }
        let here = &scene.world.char.map;
        if !scene.map_ready {
            return TripState::Going;
        }
        if trip.on_map != *here {
            trip.on_map = here.clone();
            trip.path.clear();
            trip.tries = 0;
            trip.next_ms = scene.now_ms + 500;
        }
        // Round a corner without a stop, but give an NPC time to answer.
        let turning = trip.talks == 0
            && trip.path.len() > 1
            && scene.pos.distance(trip.path[0]) <= TURN;
        if scene.now_ms < trip.next_ms && !turning {
            return TripState::Going;
        }
        let last_map = trip.map == *here;
        let target = if last_map {
            let Some(point) = trip.point else {
                return TripState::Arrived;
            };
            point
        } else {
            let Some(hops) = places::portal_graph().plan(here, &trip.map) else {
                return TripState::Failed(xlqy_core::tr!(
                    "走不到{}：没有步行的路，请找船夫或传送人",
                    xlqy_core::i18n::display_name(&trip.map)
                ));
            };
            // A portal is small: try around its middle before giving up.
            const AROUND: [(f32, f32); 5] =
                [(0.0, 0.0), (48.0, 0.0), (-48.0, 0.0), (0.0, 32.0), (0.0, -32.0)];
            let (dx, dy) = AROUND[usize::from(trip.tries) % AROUND.len()];
            Vec2::new(hops[0].point.0 + dx, hops[0].point.1 + dy)
        };
        let distance = scene.pos.distance(target);
        if last_map {
            if let Some(name) = trip.talk.clone() {
                if distance <= NEAR_NPC {
                    let found = scene.world.entities.iter().find(|entity| {
                        entity.name == name
                            && crate::world_entity_interaction(scene.world, entity) == Some("talk")
                    });
                    if let Some(npc) = found {
                        if trip.talks >= MAX_TALKS {
                            return TripState::Failed(xlqy_core::tr!("{}没有回应", name));
                        }
                        trip.talks += 1;
                        trip.next_ms = scene.now_ms + TALK_RETRY_MS;
                        steps.push(Step::command("interact", &npc.id, 0));
                        return TripState::Going;
                    }
                    if trip.tries >= 4 {
                        return TripState::Failed(xlqy_core::tr!("这里没有看到{}", name));
                    }
                }
            } else if distance <= ARRIVED {
                return TripState::Arrived;
            }
        }
        if trip.path.is_empty() {
            let mounted = scene.world.char.mount;
            let way = |riding: bool| {
                let passable = |point: Vec2| (scene.passable)(point, riding);
                route::find(&passable, scene.map_size, scene.pos, target)
            };
            let Some(path) = way(mounted) else {
                // 故事老人 and 月老 stand behind a low fence only a horse crosses.
                if mounted || way(true).is_none() {
                    return TripState::Failed(xlqy_core::tr!("{}：路走不通", trip.label));
                }
                if trip.mounts >= MAX_MOUNTS {
                    return TripState::Failed(xlqy_core::tr!("{}：要骑上坐骑才过得去", trip.label));
                }
                trip.mounts += 1;
                trip.next_ms = scene.now_ms + MOUNT_MS;
                steps.push(Step::command("mount", "", 0));
                return TripState::Going;
            };
            trip.path = path;
            trip.asked = None;
        }
        let mut turned = false;
        while trip.path.len() > 1 && scene.pos.distance(trip.path[0]) <= TURN {
            trip.path.remove(0);
            trip.tries = 0;
            turned = true;
        }
        if scene.walking && !turned {
            return TripState::Going;
        }
        // The last point follows the target: a portal is tried around its middle.
        let next = if trip.path.len() == 1 { target } else { trip.path[0] };
        if trip.asked == Some(trip.path[0]) {
            trip.tries += 1;
            if trip.tries > MAX_TRIES {
                return TripState::Failed(xlqy_core::tr!("{}：路走不通", trip.label));
            }
            if trip.tries % REPLAN_TRIES == 0 && trip.path.len() > 1 {
                trip.path.clear();
                return TripState::Going;
            }
        }
        trip.asked = Some(trip.path[0]);
        trip.next_ms = scene.now_ms + RETRY_MS;
        steps.push(Step::Walk(next));
        TripState::Going
    }
}

#[cfg(test)]
mod tests;
