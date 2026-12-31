//! Talking to the people of a quest.

use glam::Vec2;
use xlqy_core::{Convo, DialogueNodeKind, WorldSnapshot};

use super::{
    run::{Phase, QuestRun},
    PAGE_MS,
};
use crate::guide::{
    goal::{here, only_answer},
    places,
    trip::{MAX_TALKS, NEAR_NPC},
    Guide, Scene, Step, Trip,
};

impl Guide {
    /// The quest names nobody: to the person the last talk spoke of (「你先去
    /// 给韩闯说」), else back to who handed the quest out.
    pub(super) fn go_to_told(
        &mut self,
        run: &mut QuestRun,
        world: &WorldSnapshot,
        pos: Vec2,
    ) -> bool {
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
    pub(super) fn ask(
        &mut self,
        run: &mut QuestRun,
        person: String,
        title: &str,
        scene: &Scene,
    ) -> bool {
        let at = scene
            .visible(&person)
            .filter(|at| at.distance(scene.pos) <= NEAR_NPC);
        let Some(at) = at else {
            return false;
        };
        let mut trip = Trip::new(
            &scene.world.char.map,
            Some(at.into()),
            Some(&person),
            &person,
        );
        trip.talks = MAX_TALKS - 1;
        self.trip = Some(trip);
        self.status = xlqy_core::tr!("向{}问「{}」", person, title);
        run.phase = Phase::Visit(person);
        true
    }

    /// Go on with a story quest that came up since the run began.
    pub(super) fn follow_sequel(&mut self, run: &mut QuestRun, scene: &Scene) -> bool {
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
    pub(super) fn answer(
        &mut self,
        convo: &Convo,
        title: &str,
        scene: &Scene,
        steps: &mut Vec<Step>,
    ) {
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
            for name in named
                .into_iter()
                .filter(|name| marked.contains(name) || near(name))
            {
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
            let verb = if self.page.2 > 30 {
                "dialogue_close"
            } else {
                "dialogue_continue"
            };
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
