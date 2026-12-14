//! 自动任务: one quest, step by step.

use std::collections::HashSet;

use glam::Vec2;
use xlqy_core::{Convo, DialogueNodeKind, Quest, WorldSnapshot};

use super::goal::{here, hunt_trip, next_goal, only_answer, visit_trip, Goal};
use super::{places, Guide, Scene, Step, Trip, TripState, CATCH_SKILL, MAX_TALKS, MOUNT_MS, NEAR_NPC};

const PAGE_MS: u64 = 1_100;
pub(super) const SETTLE_MS: u64 = 1_500;
const NO_PROGRESS_MS: u64 = 5 * 60_000;
/// Start 仙侣助手 this close to the monster, so that it picks this one first.
const BESIDE: f32 = 160.0;
/// No such monster in view for this long: look elsewhere.
pub(super) const LOST_MS: u64 = 12_000;
/// Fighting something else for this long: walk up to the right one again.
const STRAYED_MS: u64 = 25_000;
/// 捕捉宠物 reaches this far.
const CATCH_RANGE: f32 = 60.0;
const CATCH_MS: u64 = 1_500;
const MAX_CATCHES: u8 = 8;
/// Hit the monster this often, and at most this long in one go.
const STRIKE_MS: u64 = 1_000;
const MAX_STRIKE_MS: u64 = 60_000;
/// The monster lost no life for this long: it cannot be reached from here.
const NO_HIT_MS: u64 = 10_000;

#[derive(Clone, Debug, PartialEq)]
enum Phase {
    /// Decide after `at_ms`, once the server's quest update is in.
    Decide { at_ms: u64 },
    Visit(String),
    Talk(String),
    TravelToHunt { target: String, source: places::Source },
    /// Looking for a monster that lives all over this map.
    Search { target: String, source: places::Source, seen: Vec<Vec2> },
    Hunt { target: String, source: places::Source, started_ms: u64, seen_ms: u64 },
    /// Hit the monster without 仙侣助手, which went after something else.
    Strike {
        target: String,
        source: places::Source,
        started_ms: u64,
        next_ms: u64,
        /// The monster's life and when it last changed.
        hit: (i64, u64),
    },
    /// Walk up to the animal and use 捕捉宠物 on it.
    Catch { target: String, source: places::Source, tries: u8, next_ms: u64, seen_ms: u64 },
    /// The player's turn; a quest change starts it again.
    Wait,
}

#[derive(Clone, Debug)]
pub(super) struct QuestRun {
    pub(super) id: String,
    title: String,
    /// Quests the player had at the start: a new one is this one's sequel.
    known: HashSet<String>,
    state: (i32, String, Vec<bool>),
    progress: (i64, u64),
    /// No progress counts from here: the first fight for this goal.
    hunting_since: Option<u64>,
    /// Where the hunted monster lives; none when it wanders over the map.
    home: Option<Vec2>,
    /// 仙侣助手 left this monster alone: it collects things first.
    left_alone: Option<String>,
    visited: Vec<String>,
    /// The person last sent to, who hands out the next quest.
    person: Option<String>,
    /// Who handed this quest out and still has to hear the yes: the next
    /// person says nothing before that.
    giver: Option<String>,
    /// The same person, to go back to when the quest names nobody.
    from: Option<String>,
    /// The person was asked for the next part of the story.
    asked_next: bool,
    /// Everybody was asked a second time.
    asked_again: bool,
    pub(super) started_assistant: bool,
    phase: Phase,
}

impl Guide {
    pub(super) fn tick_quest(&mut self, scene: &Scene, steps: &mut Vec<Step>) {
        let Some(mut run) = self.quest.take() else {
            return;
        };
        let keep = self.advance_quest(&mut run, scene, steps);
        if keep {
            self.quest = Some(run);
        } else {
            if run.started_assistant && scene.assistant_running {
                steps.push(Step::command("assistant_run", "", 0));
            }
            self.clear();
        }
    }

    /// One frame of 自动任务; false ends it.
    fn advance_quest(&mut self, run: &mut QuestRun, scene: &Scene, steps: &mut Vec<Step>) -> bool {
        let now = scene.now_ms;
        let quest = scene.world.quests.iter().find(|quest| quest.id == run.id);
        if let Some(quest) = quest {
            let state = quest_state(quest);
            if state != run.state {
                run.state = state;
                run.visited.clear();
                run.asked_again = false;
                let open = quest.status != "进行中" || quest.objectives.iter().any(|it| !it.complete);
                let talked = matches!(run.phase, Phase::Visit(_)) && !open;
                if let Some(trip) = self.trip.as_mut().filter(|trip| talked && trip.talks > 0) {
                    // 弦真 moves the quest on without a word and only speaks
                    // when asked once more.
                    trip.next_ms = now + SETTLE_MS;
                } else {
                    self.trip = None;
                    run.phase = Phase::Decide { at_ms: now + SETTLE_MS };
                }
            }
            let progress: i64 = quest.objectives.iter().map(|goal| goal.progress).sum();
            if progress != run.progress.0 {
                run.progress = (progress, now);
                run.hunting_since = None;
            }
        } else if !matches!(run.phase, Phase::Decide { .. } | Phase::Talk(_)) {
            self.trip = None;
            run.phase = Phase::Decide { at_ms: now + SETTLE_MS };
        }

        if let Some(convo) = &scene.world.convo {
            if !matches!(run.phase, Phase::Wait | Phase::Hunt { .. }) {
                if let Phase::Visit(npc) = &run.phase {
                    run.phase = Phase::Talk(npc.clone());
                    self.trip = None;
                }
                if let Phase::Decide { at_ms } = &mut run.phase {
                    *at_ms = now + SETTLE_MS;
                }
                self.answer(convo, &run.title, scene, steps);
                return true;
            }
        } else {
            self.page = Default::default();
        }

        match run.phase.clone() {
            Phase::Talk(npc) => {
                run.visited.push(npc);
                self.waiting = false;
                run.phase = Phase::Decide { at_ms: now + SETTLE_MS };
            }
            Phase::Decide { at_ms } if now >= at_ms => {
                return self.decide(run, quest, scene, steps);
            }
            Phase::Decide { .. } => {}
            Phase::Wait => {
                // The player did the step by hand and it gave a new quest.
                self.follow_sequel(run, scene);
            }
            Phase::Visit(npc) => match self.step_trip(scene, steps) {
                TripState::Going | TripState::Arrived => {}
                TripState::Failed(_) => {
                    // The quest may name several people; try the next one.
                    self.trip = None;
                    run.visited.push(npc);
                    run.phase = Phase::Decide { at_ms: now };
                }
            },
            Phase::TravelToHunt { target, source } => match self.step_trip(scene, steps) {
                TripState::Going => {}
                TripState::Failed(why) => return self.ask_player(run, why, steps),
                TripState::Arrived => {
                    run.home = self.trip.take().and_then(|trip| trip.point);
                    if run.home.is_none() {
                        run.phase = Phase::Search { target, source, seen: Vec::new() };
                        return true;
                    }
                    return self.begin_hunt(run, target, source, scene, steps);
                }
            },
            Phase::Search { target, source, mut seen } => {
                let visible = scene.visible(&source.name);
                if let Some(at) = visible {
                    if at.distance(scene.pos) <= BESIDE {
                        self.trip = None;
                        return self.begin_hunt(run, target, source, scene, steps);
                    }
                    let goal = self.trip.as_ref().and_then(|trip| trip.point);
                    if goal.is_none_or(|goal| goal.distance(at) > BESIDE) {
                        let here = scene.world.char.map.clone();
                        self.trip = Some(Trip::new(&here, Some(at), None, &self.status));
                    }
                }
                let going = self.trip.is_some()
                    && matches!(self.step_trip(scene, steps), TripState::Going);
                if !going && visible.is_some() {
                    // No way right up to it: the assistant may still reach it.
                    self.trip = None;
                    return self.begin_hunt(run, target, source, scene, steps);
                }
                if !going {
                    let Some(next) = scene.search_point(&seen) else {
                        let why = xlqy_core::tr!("这张地图上没找到{}", source.name);
                        return self.ask_player(run, why, steps);
                    };
                    seen.push(next);
                    self.status = xlqy_core::tr!("正在找{}", source.name);
                    let here = scene.world.char.map.clone();
                    self.trip = Some(Trip::new(&here, Some(next), None, &self.status));
                    run.phase = Phase::Search { target, source, seen };
                }
            }
            Phase::Strike { target, source, started_ms, mut next_ms, mut hit } => {
                if self.gets_nowhere(run, &target, now, steps) {
                    return true;
                }
                let monster = scene.nearest(&source.name).map(|(id, _)| id);
                let life = scene.world.entities.iter().find(|it| Some(it.id.as_str()) == monster);
                if let Some(life) = life.map(|it| it.hp).filter(|life| *life != hit.0) {
                    hit = (life, now);
                }
                // Dead, or the fight goes badly: 仙侣助手 picks up what fell
                // and heals.
                let badly = scene.weak()
                    || now > started_ms + MAX_STRIKE_MS
                    || now > hit.1 + NO_HIT_MS;
                let Some(id) = monster.filter(|_| !badly) else {
                    run.left_alone = None;
                    return self.begin_hunt(run, target, source, scene, steps);
                };
                if now >= next_ms {
                    next_ms = now + STRIKE_MS;
                    steps.push(if scene.assistant_running {
                        Step::command("assistant_run", "", 0)
                    } else if scene.world.char.mount {
                        next_ms = now + MOUNT_MS;
                        Step::command("mount", "", 0)
                    } else {
                        Step::command("interact", id, 0)
                    });
                }
                run.phase = Phase::Strike { target, source, started_ms, next_ms, hit };
            }
            Phase::Catch { target, source, mut tries, mut next_ms, mut seen_ms } => {
                let Some((id, at)) = scene.nearest(&source.name) else {
                    if now > seen_ms + LOST_MS {
                        run.phase = Phase::Search { target, source, seen: Vec::new() };
                    }
                    return true;
                };
                seen_ms = now;
                if !scene.world.quick_skill_ids.iter().any(|skill| skill == CATCH_SKILL) {
                    let why = xlqy_core::tr!("请先把「捕捉宠物」放进快捷栏，再抓{}", source.name);
                    return self.ask_player(run, why, steps);
                }
                if now >= next_ms {
                    next_ms = now + CATCH_MS;
                    if tries >= MAX_CATCHES {
                        let why = xlqy_core::tr!("抓不到{}，请自己试试，抓到了会自动继续", source.name);
                        return self.ask_player(run, why, steps);
                    }
                    if at.distance(scene.pos) > CATCH_RANGE {
                        next_ms = now + CATCH_MS / 3;
                        steps.push(Step::Walk(at));
                    } else if scene.world.char.mount {
                        // No skills on horseback.
                        next_ms = now + MOUNT_MS;
                        steps.push(Step::command("mount", "", 0));
                    } else {
                        tries += 1;
                        steps.push(Step::Catch { id: id.to_owned(), at });
                    }
                }
                run.phase = Phase::Catch { target, source, tries, next_ms, seen_ms };
            }
            Phase::Hunt { target, source, started_ms, seen_ms } => {
                let visible = scene.visible(&source.name);
                let strayed = visible.is_some_and(|at| at.distance(scene.pos) > BESIDE)
                    && now > started_ms.max(run.progress.1) + STRAYED_MS;
                if visible.is_some() && !strayed {
                    run.phase = Phase::Hunt {
                        target: target.clone(),
                        source: source.clone(),
                        started_ms,
                        seen_ms: now,
                    };
                } else if let Some(home) = run.home.filter(|_| visible.is_none()) {
                    // 仙侣助手 followed something else: back to where the
                    // monster lives. At its place, wait for it to come back.
                    if now > seen_ms + LOST_MS && home.distance(scene.pos) > NEAR_NPC {
                        run.left_alone = Some(source.name);
                        run.phase = Phase::Decide { at_ms: now };
                        return true;
                    }
                } else if strayed || now > seen_ms + LOST_MS {
                    if strayed {
                        run.left_alone = Some(source.name.clone());
                    }
                    run.phase = Phase::Search { target, source, seen: Vec::new() };
                    return true;
                }
                if !scene.assistant_running && now > started_ms + 8_000 {
                    run.started_assistant = false;
                    let why = xlqy_core::tr!("仙侣助手停了，请自己打{}，打够了会自动继续", source.name);
                    return self.ask_player(run, why, steps);
                }
                self.gets_nowhere(run, &target, now, steps);
            }
        }
        true
    }

    /// Five minutes of fighting without progress: the player has to look.
    fn gets_nowhere(
        &mut self,
        run: &mut QuestRun,
        target: &str,
        now: u64,
        steps: &mut Vec<Step>,
    ) -> bool {
        if !run.hunting_since.is_some_and(|since| now > since + NO_PROGRESS_MS) {
            return false;
        }
        if run.started_assistant {
            steps.push(Step::command("assistant_run", "", 0));
            run.started_assistant = false;
        }
        let why = xlqy_core::tr!("打了 5 分钟没拿到{}，请检查仙侣助手的设置", target);
        self.ask_player(run, why, steps)
    }

    /// Start 仙侣助手 here, or leave the gathering to the player.
    fn begin_hunt(
        &mut self,
        run: &mut QuestRun,
        target: String,
        source: places::Source,
        scene: &Scene,
        steps: &mut Vec<Step>,
    ) -> bool {
        let now = scene.now_ms;
        if source.gather {
            let what = xlqy_core::tr!("请在这里采集{}，采够了会自动继续", target);
            return self.ask_player(run, what, steps);
        }
        run.hunting_since.get_or_insert(now);
        if source.catch {
            self.status = xlqy_core::tr!("正在捕捉{}", source.name);
            run.phase = Phase::Catch { target, source, tries: 0, next_ms: now, seen_ms: now };
            return true;
        }
        self.status = xlqy_core::tr!("正在打{}", source.name);
        let left_alone = run.left_alone.as_ref() == Some(&source.name);
        if left_alone && !scene.weak() && scene.visible(&source.name).is_some() {
            run.phase = Phase::Strike {
                target,
                source,
                started_ms: now,
                next_ms: now,
                hit: (0, now),
            };
            return true;
        }
        run.started_assistant = true;
        run.phase = Phase::Hunt { target, source, started_ms: now, seen_ms: now };
        steps.push(Step::command("assistant_run", "", 1));
        true
    }

    fn ask_player(&mut self, run: &mut QuestRun, what: String, steps: &mut Vec<Step>) -> bool {
        self.trip = None;
        run.phase = Phase::Wait;
        self.waiting = true;
        self.status.clone_from(&what);
        steps.push(Step::Notice(what));
        true
    }

    fn decide(
        &mut self,
        run: &mut QuestRun,
        quest: Option<&Quest>,
        scene: &Scene,
        steps: &mut Vec<Step>,
    ) -> bool {
        self.waiting = false;
        let world = scene.world;
        let Some(quest) = quest.filter(|quest| quest.status == "进行中") else {
            // Done: go on with the quest this one handed out, if any.
            if self.follow_sequel(run, scene) {
                return true;
            }
            // 朱妮 hands out the next part of the story in another talk. Only
            // for the story: a repeatable quest would never end.
            let story = quest.filter(|quest| quest.hierarchy.iter().any(|level| level == "主线任务"));
            if let (Some(quest), Some(person)) = (story, run.person.clone()) {
                if !std::mem::replace(&mut run.asked_next, true)
                    && self.ask(run, person, &quest.title, scene) {
                    return true;
                }
            }
            steps.push(Step::Notice(xlqy_core::tr!("任务「{}」已结束，自动任务停止", run.title)));
            return false;
        };
        if let Some(giver) = run.giver.take() {
            if self.ask(run, giver, &quest.title, scene) {
                return true;
            }
        }
        match next_goal(quest, here(world, scene.pos), &run.visited) {
            Goal::Hunt { target, source, place } => {
                let trip = hunt_trip(&source, place);
                self.status = trip.label.clone();
                self.trip = Some(trip);
                run.phase = Phase::TravelToHunt { target, source };
            }
            Goal::Visit { npc, place } => {
                self.told.clear();
                self.send_to(run, npc, place);
            }
            // 序言 stays on the list for good; 韩闯 hands out 仙侣起程 beside it.
            Goal::Player(_) if self.follow_sequel(run, scene) => {}
            Goal::Player(_) if quest.objectives.iter().all(|goal| goal.complete)
                && self.go_to_told(run, world, scene.pos) => {}
            // 捕捉山鸡 is on the list before 韩闯 hears the yes: the first talk
            // accepts it, the second hands it in.
            Goal::Player(_)
                if !run.asked_again
                    && !run.visited.is_empty()
                    && quest.objectives.iter().all(|goal| goal.complete) =>
            {
                run.asked_again = true;
                run.visited.clear();
            }
            Goal::Player(why) => return self.ask_player(run, why, steps),
        }
        true
    }

    fn send_to(&mut self, run: &mut QuestRun, npc: String, place: places::Place) {
        let trip = visit_trip(&npc, place);
        self.status.clone_from(&trip.label);
        self.trip = Some(trip);
        run.person = Some(npc.clone());
        run.phase = Phase::Visit(npc);
    }

    /// The quest names nobody: to the person the last talk spoke of (「你先去
    /// 给韩闯说」), else back to who handed the quest out.
    fn go_to_told(&mut self, run: &mut QuestRun, world: &WorldSnapshot, pos: Vec2) -> bool {
        let told = std::iter::from_fn(|| self.told.pop()).map(str::to_owned);
        let next = told.chain(run.from.take()).find_map(|npc| {
            if run.visited.contains(&npc) {
                return None;
            }
            let place = places::nearest(here(world, pos), places::npc_places(&npc), "")?;
            Some((npc, place))
        });
        let Some((npc, place)) = next else {
            return false;
        };
        self.send_to(run, npc, place);
        true
    }

    /// One more talk with a person standing right here; false when nobody is.
    fn ask(&mut self, run: &mut QuestRun, person: String, title: &str, scene: &Scene) -> bool {
        let at = scene.visible(&person).filter(|at| at.distance(scene.pos) <= NEAR_NPC);
        let Some(at) = at else {
            return false;
        };
        let mut trip = Trip::new(&scene.world.char.map, Some(at), Some(&person), &person);
        trip.talks = MAX_TALKS - 1;
        self.trip = Some(trip);
        self.status = xlqy_core::tr!("向{}问「{}」", person, title);
        run.phase = Phase::Visit(person);
        true
    }

    /// Go on with a story quest that came up since the run began.
    fn follow_sequel(&mut self, run: &mut QuestRun, scene: &Scene) -> bool {
        let next = scene
            .world
            .quests
            .iter()
            // The daily activities show up late and are nobody's sequel.
            .filter(|quest| !quest.activity && quest.status == "进行中")
            .find(|quest| !run.known.contains(&quest.id));
        let Some(next) = next else {
            return false;
        };
        let (started_assistant, from) = (run.started_assistant, run.person.take());
        let giver = from.clone().filter(|_| !run.asked_next);
        *run = QuestRun::new(next, scene.world, scene.now_ms);
        run.started_assistant = started_assistant;
        run.giver = giver;
        run.person.clone_from(&from);
        run.from = from;
        self.tracked = Some(next.id.clone());
        self.waiting = false;
        true
    }

    /// Turn the page, or give the only answer that goes on.
    fn answer(&mut self, convo: &Convo, title: &str, scene: &Scene, steps: &mut Vec<Step>) {
        let now = scene.now_ms;
        let key = format!("{}/{}", convo.interaction_id, convo.node_id);
        if self.page.0 != key {
            self.page = (key, now + PAGE_MS, 0);
            // A person to go to on another map is marked by a colour; the
            // others there are only part of the story.
            let here = here(scene.world, scene.pos);
            let marked = places::npcs_in_text(&convo.text, usize::MAX);
            let near = |name: &&str| {
                places::nearest(here, places::npc_places(name), "")
                    .is_some_and(|place| place.map == here.map)
            };
            let named = places::npcs_in_text(&convo.text, 2);
            for name in named.into_iter().filter(|name| marked.contains(name) || near(name)) {
                self.told.retain(|told| *told != name);
                self.told.push(name);
            }
            return;
        }
        if now < self.page.1 {
            return;
        }
        self.page.1 = now + PAGE_MS;
        if convo.kind == DialogueNodeKind::Input {
            self.waiting = true;
            self.status = xlqy_core::tr!("请输入回答").into();
            return;
        }
        if convo.choices.is_empty() {
            self.waiting = false;
            self.page.2 += 1;
            let verb = if self.page.2 > 30 { "dialogue_close" } else { "dialogue_continue" };
            steps.push(Step::command(verb, "", 0));
            return;
        }
        match only_answer(convo, title) {
            Some(index) if self.page.2 == 0 => {
                self.page.2 = 1;
                self.page.1 = now + 3 * PAGE_MS;
                steps.push(Step::command("dialogue_choose", "", index as i32));
            }
            _ => {
                self.waiting = true;
                self.status = xlqy_core::tr!("请选择回答").into();
            }
        }
    }
}

impl QuestRun {
    pub(super) fn new(quest: &Quest, world: &WorldSnapshot, now_ms: u64) -> Self {
        Self {
            id: quest.id.clone(),
            title: quest.title.clone(),
            known: world.quests.iter().map(|quest| quest.id.clone()).collect(),
            state: quest_state(quest),
            progress: (quest.objectives.iter().map(|goal| goal.progress).sum(), now_ms),
            hunting_since: None,
            home: None,
            left_alone: None,
            visited: Vec::new(),
            person: None,
            giver: None,
            from: None,
            asked_next: false,
            asked_again: false,
            started_assistant: false,
            phase: Phase::Decide { at_ms: now_ms },
        }
    }
}

fn quest_state(quest: &Quest) -> (i32, String, Vec<bool>) {
    (
        quest.step,
        quest.status.clone(),
        quest.objectives.iter().map(|goal| goal.complete).collect(),
    )
}
