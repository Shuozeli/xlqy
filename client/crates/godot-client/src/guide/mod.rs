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
mod quest;

use glam::Vec2;
use xlqy_core::wayfinding::{places, trip, QuestText, Trip, TripScene, TripState, TripStep};
use xlqy_core::{Quest, WorldSnapshot};

use goal::{here, hunt_trip, next_goal, visit_trip, Goal};
use quest::QuestRun;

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
    /// Whether a point can be crossed, on foot or (`true`) mounted: a mount
    /// passes over low fences.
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
        nearest_seen(self.world, name, self.pos)
    }

    /// The nearest point of the map not looked at yet, outside the city.
    fn search_point(&self, seen: &[Vec2]) -> Option<Vec2> {
        let seen: Vec<(f32, f32)> = seen.iter().map(|point| (*point).into()).collect();
        let passable = |(x, y): (f32, f32)| (self.passable)(Vec2::new(x, y), false);
        places::search_point(here(self.world, self.pos), self.map_size.into(), &seen, &passable)
            .map(Into::into)
    }
}

/// The closest living one of this name in view.
fn nearest_seen<'a>(world: &'a WorldSnapshot, name: &str, pos: Vec2) -> Option<(&'a str, Vec2)> {
    world
        .entities
        .iter()
        .filter(|entity| entity.name == name && entity.state != 8 && entity.kind != "corpse")
        .map(|entity| (entity.id.as_str(), Vec2::new(entity.x as f32, entity.y as f32)))
        .min_by(|a, b| a.1.distance(pos).total_cmp(&b.1.distance(pos)))
}

/// The texts of a quest, for the links in them.
pub fn quest_text(quest: &Quest) -> QuestText<'_> {
    QuestText {
        quest: &quest.id,
        npc: &quest.npc,
        requirement: &quest.text,
        description: &quest.description,
    }
}

/// What the guide wants done.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Walk(Vec2),
    /// 轻功 over a low fence.
    Jump(Vec2),
    /// Up from 打坐.
    Stand,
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

/// The one guide of the running character.
#[derive(Default)]
pub struct Guide {
    trip: Option<Trip>,
    quest: Option<QuestRun>,
    status: String,
    waiting: bool,
    page: (String, u64, u32),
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
        self.trip.as_ref().map(|trip| trip.maps_ahead(here)).unwrap_or_default()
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
                TripState::Ended(why) => {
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
        let passable = |(x, y): (f32, f32), riding| (scene.passable)(Vec2::new(x, y), riding);
        let person = |name: &str| {
            let found = scene.world.entities.iter().find(|entity| {
                entity.name == name
                    && crate::world_entity_interaction(scene.world, entity) == Some("talk")
            });
            found.map(|npc| npc.id.clone())
        };
        let mut asked = Vec::new();
        let state = trip.step(
            &TripScene {
                map: &scene.world.char.map,
                map_ready: scene.map_ready,
                pos: scene.pos.into(),
                walking: scene.walking,
                mounted: scene.world.char.mount,
                has_mount: xlqy_core::wayfinding::has_mount(scene.world),
                assistant_running: scene.assistant_running,
                talking: scene.world.convo.is_some(),
                life: scene.world.char.life[0],
                stamina: (scene.world.char.thew[0], scene.world.char.thew[1]),
                now_ms: scene.now_ms,
                map_size: scene.map_size.into(),
                passable: &passable,
                person: &person,
            },
            &mut asked,
        );
        if asked.contains(&TripStep::Rest) {
            steps.push(Step::Notice(xlqy_core::wayfinding::rest_text()));
        }
        steps.extend(asked.into_iter().map(|step| match step {
            TripStep::Walk((x, y)) => Step::Walk(Vec2::new(x, y)),
            TripStep::Jump((x, y)) => Step::Jump(Vec2::new(x, y)),
            TripStep::Rest => Step::command("rest", "", 0),
            TripStep::Stand => Step::Stand,
            TripStep::StopAssistant => Step::command("assistant_run", "", 0),
            TripStep::Mount => Step::command("mount", "", 0),
            TripStep::Interact(id) => Step::command("interact", &id, 0),
        }));
        state
    }
}

#[cfg(test)]
mod tests;
