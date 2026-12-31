//! What comes next in a quest.

use xlqy_core::Quest;

use super::run::{Phase, QuestRun};
use crate::guide::goal::{here, hunt_trip, next_goal, visit_trip, Goal};
use crate::guide::{places, Guide, Scene, Step};

impl Guide {
    pub(super) fn decide(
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
            let story =
                quest.filter(|quest| quest.hierarchy.iter().any(|level| level == "主线任务"));
            if let (Some(quest), Some(person)) = (story, run.person.clone()) {
                if !std::mem::replace(&mut run.asked_next, true)
                    && self.ask(run, person, &quest.title, scene)
                {
                    return true;
                }
            }
            steps.push(Step::Notice(xlqy_core::tr!(
                "任务「{}」已结束，自动任务停止",
                run.title
            )));
            return false;
        };
        if let Some(giver) = run.giver.take() {
            if self.ask(run, giver, &quest.title, scene) {
                return true;
            }
        }
        match next_goal(quest, here(world, scene.pos), &run.visited) {
            Goal::Hunt {
                target,
                source,
                place,
            } => {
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
            Goal::Player(_)
                if quest.objectives.iter().all(|goal| goal.complete)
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

    pub(super) fn send_to(&mut self, run: &mut QuestRun, npc: String, place: places::Place) {
        let trip = visit_trip(&npc, place);
        self.status.clone_from(&trip.label);
        self.trip = Some(trip);
        run.person = Some(npc.clone());
        run.phase = Phase::Visit(npc);
    }
}
