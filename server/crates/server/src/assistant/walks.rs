//! A walk of the 仙侣助手, from the wish to the planned route
//! (docs/design/xlqy-3.0-fix-list.md, F1). Step one asks a worker for the
//! route; step two, `session::assistant_motion::set_out`, runs as a later
//! turn of the character's session and checks everything again.

use super::Intent;
use crate::world::route_planning::{RouteAnswer, RouteQuestion};
use crate::world::worker_steps::Asker;
use crate::world::{LaterStep, World};
use xlqy3_shared::models::PlayerState;

/// What the hero is walking for.
#[derive(Debug, Clone)]
pub(crate) enum WalkFor {
    /// `NavigateToEntity` or `NavigateToRoam`.
    Intent(Intent),
    /// To the NPC that takes 兑换 items.
    Exchange { run_id: u64, revision: u64 },
}

impl WalkFor {
    /// Tells this walk from the one before it.
    pub(crate) fn tag(&self) -> u64 {
        match self {
            Self::Intent(
                Intent::NavigateToEntity { navigation_id, .. }
                | Intent::NavigateToRoam { navigation_id, .. },
            ) => *navigation_id,
            Self::Intent(_) => 0,
            Self::Exchange { run_id, .. } => *run_id,
        }
    }
}

/// A walk whose route has been planned, or could not be.
#[derive(Debug)]
pub(crate) struct PlannedWalk {
    pub walk: WalkFor,
    pub question: RouteQuestion,
    pub answer: RouteAnswer,
    /// The hero was running when the route was asked for.
    pub was_running: bool,
}

impl World {
    /// Step one. An answer that is there already comes back; otherwise it
    /// arrives at the session as a [`LaterStep`].
    pub(crate) fn plan_walk(
        &mut self,
        player: &PlayerState,
        walk: WalkFor,
        to: (u16, u16),
    ) -> Option<PlannedWalk> {
        let question = RouteQuestion {
            map: player.map.clone(),
            from: (player.x, player.y),
            to,
            over_low: player.is_mounted(),
        };
        let was_running = player.move_running;
        let name = player.name.clone();
        let tag = walk.tag();
        let then = {
            let (name, walk, question) = (name.clone(), walk.clone(), question.clone());
            move |world: &mut World, answer| {
                let planned = PlannedWalk {
                    walk,
                    question,
                    answer,
                    was_running,
                };
                world.mailboxes.later.post(&name, LaterStep::Walk(planned));
            }
        };
        let (answer, _) = self
            .plan_route(Asker::Walk(name), tag, question.clone(), then)
            .err()?;
        Some(PlannedWalk {
            walk,
            question,
            answer,
            was_running,
        })
    }

    /// The route for `walk` is still being planned.
    pub(crate) fn plans_walk(&self, name: &str, walk: &WalkFor) -> bool {
        self.workers
            .is_open(&Asker::Walk(name.to_owned()), walk.tag())
    }
}
