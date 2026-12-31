//! 自动任务: one quest, step by step.

mod decide;
mod hunt;
mod run;
mod talk;

pub(super) use run::QuestRun;

use glam::Vec2;
use run::{quest_state, Phase};

use crate::guide::{
    trip::{MOUNT_MS, NEAR_NPC},
    Guide, Scene, Step, Trip, TripState, CATCH_SKILL,
};

const PAGE_MS: u64 = 1_100;
pub(super) const SETTLE_MS: u64 = 1_500;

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
                let open =
                    quest.status != "进行中" || quest.objectives.iter().any(|it| !it.complete);
                let talked = matches!(run.phase, Phase::Visit(_)) && !open;
                if let Some(trip) = self.trip.as_mut().filter(|trip| talked && trip.talks > 0) {
                    // 弦真 moves the quest on without a word and only speaks
                    // when asked once more.
                    trip.next_ms = now + SETTLE_MS;
                } else {
                    self.trip = None;
                    run.phase = Phase::Decide {
                        at_ms: now + SETTLE_MS,
                    };
                }
            }
            let progress: i64 = quest.objectives.iter().map(|goal| goal.progress).sum();
            if progress != run.progress.0 {
                run.progress = (progress, now);
                run.hunting_since = None;
            }
        } else if !matches!(run.phase, Phase::Decide { .. } | Phase::Talk(_)) {
            self.trip = None;
            run.phase = Phase::Decide {
                at_ms: now + SETTLE_MS,
            };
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
                run.phase = Phase::Decide {
                    at_ms: now + SETTLE_MS,
                };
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
                TripState::Ended(_) => {
                    // The quest may name several people; try the next one.
                    self.trip = None;
                    run.visited.push(npc);
                    run.phase = Phase::Decide { at_ms: now };
                }
            },
            Phase::TravelToHunt { target, source } => match self.step_trip(scene, steps) {
                TripState::Going => {}
                TripState::Ended(why) => return self.ask_player(run, why, steps),
                TripState::Arrived => {
                    run.home = self.trip.take().and_then(|trip| trip.point).map(Vec2::from);
                    if run.home.is_none() {
                        run.phase = Phase::Search {
                            target,
                            source,
                            seen: Vec::new(),
                        };
                        return true;
                    }
                    return self.begin_hunt(run, target, source, scene, steps);
                }
            },
            Phase::Search {
                target,
                source,
                mut seen,
            } => {
                let visible = scene.visible(&source.name);
                if let Some(at) = visible {
                    if at.distance(scene.pos) <= BESIDE {
                        self.trip = None;
                        return self.begin_hunt(run, target, source, scene, steps);
                    }
                    let goal = self
                        .trip
                        .as_ref()
                        .and_then(|trip| trip.point)
                        .map(Vec2::from);
                    if goal.is_none_or(|goal| goal.distance(at) > BESIDE) {
                        let here = scene.world.char.map.clone();
                        self.trip = Some(Trip::new(&here, Some(at.into()), None, &self.status));
                    }
                }
                let going =
                    self.trip.is_some() && matches!(self.step_trip(scene, steps), TripState::Going);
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
                    self.trip = Some(Trip::new(&here, Some(next.into()), None, &self.status));
                    run.phase = Phase::Search {
                        target,
                        source,
                        seen,
                    };
                }
            }
            Phase::Strike {
                target,
                source,
                started_ms,
                mut next_ms,
                mut hit,
            } => {
                if self.gets_nowhere(run, &target, now, steps) {
                    return true;
                }
                let monster = scene.nearest(&source.name).map(|(id, _)| id);
                let life = scene
                    .world
                    .entities
                    .iter()
                    .find(|it| Some(it.id.as_str()) == monster);
                if let Some(life) = life.map(|it| it.hp).filter(|life| *life != hit.0) {
                    hit = (life, now);
                }
                // Dead, or the fight goes badly: 仙侣助手 picks up what fell
                // and heals.
                let badly =
                    scene.weak() || now > started_ms + MAX_STRIKE_MS || now > hit.1 + NO_HIT_MS;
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
                run.phase = Phase::Strike {
                    target,
                    source,
                    started_ms,
                    next_ms,
                    hit,
                };
            }
            Phase::Catch {
                target,
                source,
                mut tries,
                mut next_ms,
                mut seen_ms,
            } => {
                let Some((id, at)) = scene.nearest(&source.name) else {
                    if now > seen_ms + LOST_MS {
                        run.phase = Phase::Search {
                            target,
                            source,
                            seen: Vec::new(),
                        };
                    }
                    return true;
                };
                seen_ms = now;
                if !scene
                    .world
                    .quick_skill_ids
                    .iter()
                    .any(|skill| skill == CATCH_SKILL)
                {
                    let why = xlqy_core::tr!("请先把「捕捉宠物」放进快捷栏，再抓{}", source.name);
                    return self.ask_player(run, why, steps);
                }
                if now >= next_ms {
                    next_ms = now + CATCH_MS;
                    if tries >= MAX_CATCHES {
                        let why =
                            xlqy_core::tr!("抓不到{}，请自己试试，抓到了会自动继续", source.name);
                        return self.ask_player(run, why, steps);
                    }
                    if at.distance(scene.pos) > CATCH_RANGE {
                        next_ms = now + CATCH_MS / 3;
                        steps.push(Step::Walk(at));
                    } else if scene.world.char.mount {
                        // No skills while mounted.
                        next_ms = now + MOUNT_MS;
                        steps.push(Step::command("mount", "", 0));
                    } else {
                        tries += 1;
                        steps.push(Step::Catch {
                            id: id.to_owned(),
                            at,
                        });
                    }
                }
                run.phase = Phase::Catch {
                    target,
                    source,
                    tries,
                    next_ms,
                    seen_ms,
                };
            }
            Phase::Hunt {
                target,
                source,
                started_ms,
                seen_ms,
            } => {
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
                    run.phase = Phase::Search {
                        target,
                        source,
                        seen: Vec::new(),
                    };
                    return true;
                }
                if !scene.assistant_running && now > started_ms + 8_000 {
                    run.started_assistant = false;
                    let why =
                        xlqy_core::tr!("仙侣助手停了，请自己打{}，打够了会自动继续", source.name);
                    return self.ask_player(run, why, steps);
                }
                self.gets_nowhere(run, &target, now, steps);
            }
        }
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
}
