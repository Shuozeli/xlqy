//! Routes, planned by the workers (docs/design/xlqy-3.0-fix-list.md, F1).
//!
//! A search across a map can take many milliseconds, and whether it will is
//! not known before. So no route is planned on the game thread, not even a
//! short one.

use std::sync::Arc;

use super::worker_steps::Asker;
use super::{LaterStep, World};
use crate::passability::{PassabilityMap, SourcePath};
use crate::workers::NotReady;
use xlqy3_shared::models::PlayerState;

/// From where to where; the map itself never changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RouteQuestion {
    pub map: String,
    pub from: (u16, u16),
    pub to: (u16, u16),
    /// Mounted players and flying monsters cross low obstacles.
    pub over_low: bool,
}

/// `Ok(None)`: there is no way. `Err`: nobody knows yet.
pub(crate) type RouteAnswer = Result<Option<SourcePath>, NotReady>;

impl RouteQuestion {
    pub(crate) fn answer(&self, passability: &PassabilityMap) -> Option<SourcePath> {
        passability
            .find_source_path(
                &self.map,
                self.from.0,
                self.from.1,
                self.to.0,
                self.to.1,
                self.over_low,
            )
            .filter(|path| !path.waypoints.is_empty())
    }
}

/// The route an actor on its way changes to at the next waypoint, when its
/// destination has moved (`m_Dest`). It is asked for as soon as the new
/// destination is known, and starts at that waypoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NextRoute {
    question: RouteQuestion,
    /// Set once a worker has answered.
    path: Option<Option<SourcePath>>,
}

impl NextRoute {
    /// The question to ask, unless it is the one asked already.
    pub(crate) fn ask(next: &mut Option<Self>, question: RouteQuestion) -> Option<RouteQuestion> {
        if next.as_ref().is_some_and(|next| next.question == question) {
            return None;
        }
        *next = Some(Self {
            question: question.clone(),
            path: None,
        });
        Some(question)
    }

    /// Keep an answer that is still wanted. Without a result the actor goes
    /// on along its old route, and asks again from the waypoint after this.
    pub(crate) fn answered(next: &mut Option<Self>, question: &RouteQuestion, answer: RouteAnswer) {
        if let (Some(next), Ok(path)) = (next, answer) {
            if next.question == *question {
                next.path = Some(path);
            }
        }
    }

    /// At the waypoint: the answer to `question`, or `Err` while there is
    /// none.
    pub(crate) fn take(
        next: &mut Option<Self>,
        question: &RouteQuestion,
        passability: &PassabilityMap,
    ) -> Result<Option<SourcePath>, ()> {
        // A unit test that moves an actor without a world has no workers.
        #[cfg(test)]
        if next.is_none() {
            return Ok(question.answer(passability));
        }
        let _ = passability;
        match next.take() {
            Some(Self {
                question: asked,
                path: Some(path),
            }) if asked == *question => Ok(path),
            _ => Err(()),
        }
    }
}

impl World {
    /// Step one of anything that needs a route; see [`World::ask_worker`].
    pub(crate) fn plan_route<Then>(
        &mut self,
        asker: Asker,
        tag: u64,
        question: RouteQuestion,
        then: Then,
    ) -> Result<(), (RouteAnswer, Then)>
    where
        Then: FnOnce(&mut World, RouteAnswer) + Send + 'static,
    {
        let data = Arc::clone(&self.data);
        self.ask_worker(asker, tag, move || question.answer(&data.passability), then)
    }

    /// Ask for the routes the maps' monsters and companions want.
    pub(crate) fn ask_npc_routes(&mut self) {
        let mut wishes = Vec::new();
        for (name, map) in &mut self.maps {
            for wish in std::mem::take(&mut map.route_wishes) {
                if let Some(question) = map.question_of(&wish) {
                    wishes.push((name.clone(), wish, question));
                }
            }
        }
        for (map, wish, question) in wishes {
            let asker = Asker::Npc {
                map: map.clone(),
                id: wish.npc.clone(),
            };
            let asked = question.clone();
            let then = move |world: &mut World, answer: RouteAnswer| {
                if let Some(map) = world.maps.get_mut(&map) {
                    map.use_route_answer(wish, &question, answer);
                }
            };
            if let Err((answer, then)) = self.plan_route(asker, 0, asked, then) {
                then(self, answer);
            }
        }
    }

    /// The destination of the assistant's walk has changed: ask for the
    /// route from the next waypoint.
    pub(crate) fn ask_next_walk(&mut self, player: &PlayerState) {
        let name = &player.name;
        let Some(walk) = self.assistant_navigations.get_mut(name) else {
            return;
        };
        let Some(question) = walk.next_question(player.is_mounted()) else {
            return;
        };
        let Some(question) = NextRoute::ask(&mut walk.next_route, question) else {
            return;
        };
        let (asked, name) = (question.clone(), name.to_owned());
        let then = {
            let name = name.clone();
            move |world: &mut World, answer: RouteAnswer| {
                if let Some(walk) = world.assistant_navigations.get_mut(&name) {
                    NextRoute::answered(&mut walk.next_route, &question, answer);
                }
            }
        };
        if let Err((answer, then)) = self.plan_route(Asker::Walk(name), 0, asked, then) {
            then(self, answer);
        }
    }
}

impl World {
    /// A route the client of `name` asked for as its `request`. `frame` makes
    /// the answer, which reaches the client later through its session; what
    /// the player does meanwhile does not wait for it. A session that is
    /// gone by then gets nothing.
    pub(crate) fn plan_route_for_client(
        &mut self,
        name: &str,
        request: u64,
        question: RouteQuestion,
        frame: impl FnOnce(RouteAnswer) -> Vec<u8> + Send + 'static,
    ) {
        let Some(session) = self.mailboxes.later.address(name) else {
            return;
        };
        let asker = Asker::Client {
            name: name.to_owned(),
            request,
        };
        let then = move |_: &mut World, answer: RouteAnswer| {
            let _ = session.send(LaterStep::Frame(frame(answer)));
        };
        if let Err((answer, then)) = self.plan_route(asker, 0, question, then) {
            then(self, answer);
        }
    }
}
