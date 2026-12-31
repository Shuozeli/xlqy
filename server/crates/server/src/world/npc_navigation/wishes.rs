//! What a monster or companion wants a route for, and what happens once a
//! worker has answered (docs/design/xlqy-3.0-fix-list.md, F1).
//!
//! In between the game goes on: the actor may have died, been moved, been
//! told to attack, or walked on along an older route. So the answer is held
//! against the actor as it is now, and dropped when it does not fit.

use super::{NpcNavigationRoute, NpcNavigationState};
use crate::passability::{PassabilityMap, SourcePath, CELL_HEIGHT, CELL_WIDTH};
use crate::world::route_planning::{NextRoute, RouteAnswer, RouteQuestion};
use crate::world::{npc_view, MapInstance};
use xlqy3_shared::models::{EntityState, MotionPlanSource, NpcInstance, S2cMsg};

/// How often an order of the owner is asked again when it got no answer.
const ORDER_TRIES: u8 = 3;

/// An actor that has walked on while it waited joins the new route at one of
/// its first cells.
const JOIN_WITHIN: usize = 8;

/// What an actor does when there is no way to where it was sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::world) enum NoWay {
    /// Source `DoRun`: it stands.
    Stand,
    /// It goes on with what it did.
    Stay,
    /// A companion is put beside its owner.
    Land((u16, u16)),
}

#[derive(Debug, Clone)]
struct Start {
    asked: NpcNavigationState,
    to: (u16, u16),
    source: MotionPlanSource,
    no_way: NoWay,
    tries: u8,
}

#[derive(Debug, Clone)]
pub(in crate::world) struct RouteWish {
    pub(in crate::world) npc: String,
    /// `None`: the actor is on its way and its destination has changed.
    start: Option<Start>,
}

impl RouteWish {
    pub(in crate::world) fn turn(npc: &str) -> Self {
        Self {
            npc: npc.into(),
            start: None,
        }
    }

    /// `None` for an actor that cannot walk.
    pub(in crate::world) fn start(npc: &NpcInstance, to: (u16, u16)) -> Option<Self> {
        let asked = NpcNavigationState::from(npc);
        NpcNavigationRoute::walks(&asked).then(|| Self {
            npc: npc.id.clone(),
            start: Some(Start {
                asked,
                to,
                source: MotionPlanSource::Scripted,
                no_way: NoWay::Stand,
                tries: 1,
            }),
        })
    }

    pub(in crate::world) fn or(mut self, no_way: NoWay) -> Self {
        if let Some(start) = &mut self.start {
            start.no_way = no_way;
        }
        self
    }

    /// The owner's order.
    pub(in crate::world) fn ordered(mut self) -> Self {
        if let Some(start) = &mut self.start {
            start.source = MotionPlanSource::Manual;
            start.tries = ORDER_TRIES;
        }
        self
    }
}

fn cell((x, y): (u16, u16)) -> (u16, u16) {
    (x / CELL_WIDTH, y / CELL_HEIGHT)
}

/// `path` from where the actor is now. `None` when it is no longer near it.
fn joined(mut path: SourcePath, asked: (u16, u16), now: (u16, u16)) -> Option<SourcePath> {
    if cell(asked) != cell(now) {
        let passed = path
            .waypoints
            .iter()
            .take(JOIN_WITHIN)
            .position(|&waypoint| cell(waypoint) == cell(now))?;
        path.waypoints.drain(..=passed);
    }
    (!path.waypoints.is_empty()).then_some(path)
}

/// Whether the actor may still start the walk it was asked for: nothing but
/// walking has happened to it.
fn still_walks(npc: &NpcInstance, asked: &NpcNavigationState) -> bool {
    let now = NpcNavigationState::from(npc);
    npc.hp > 0
        && NpcNavigationRoute::walks(&now)
        && npc.effects.timers[crate::effects::TIMER_FIXUP] <= 0
        && npc.effects.timers[crate::effects::TIMER_FAINT] <= 0
        && now.flying == asked.flying
        && (now.state == asked.state || matches!(now.state, EntityState::Stand | EntityState::Run))
}

impl MapInstance {
    /// Note the routes a pass over this map wants. The world asks the
    /// workers for them after the pass.
    pub(in crate::world) fn want_routes(
        &mut self,
        wishes: Vec<RouteWish>,
        passability: &PassabilityMap,
    ) {
        // A companion that sets out for something else, such as a fight, gets
        // no answer for the order any more.
        for wish in &wishes {
            let start = wish.start.as_ref();
            if start.is_some_and(|start| start.source != MotionPlanSource::Manual) {
                self.order_has_answer(&wish.npc);
            }
        }
        #[cfg(test)]
        if !self.hold_route_wishes {
            for wish in wishes {
                if let Some(question) = self.question_of(&wish) {
                    let answer = Ok(question.answer(passability));
                    self.use_route_answer(wish, &question, answer);
                }
            }
            return;
        }
        let _ = passability;
        self.route_wishes.extend(wishes);
    }

    /// What to ask for `wish`; `None` when it is asked already or has become
    /// pointless.
    pub(in crate::world) fn question_of(&mut self, wish: &RouteWish) -> Option<RouteQuestion> {
        let Some(start) = &wish.start else {
            let route = &mut self.npc_routes.get_mut(&wish.npc)?.route;
            let question = route.next_question()?;
            return NextRoute::ask(&mut route.next_route, question);
        };
        Some(RouteQuestion {
            map: self.name.clone(),
            from: (start.asked.x, start.asked.y),
            to: start.to,
            over_low: start.asked.flying,
        })
    }

    pub(in crate::world) fn use_route_answer(
        &mut self,
        wish: RouteWish,
        question: &RouteQuestion,
        answer: RouteAnswer,
    ) {
        let RouteWish { npc: id, start } = wish;
        let Some(start) = start else {
            if let Some(motion) = self.npc_routes.get_mut(&id) {
                NextRoute::answered(&mut motion.route.next_route, question, answer);
            }
            return;
        };
        if start.source == MotionPlanSource::Manual {
            self.order_has_answer(&id);
        }
        let index = self.npc_index.find_id_mut(&self.npcs, &id);
        let Some(npc) = index.and_then(|index| self.npcs.get_mut(index)) else {
            return;
        };
        let fits = still_walks(npc, &start.asked);
        if !fits {
            self.follow_again(&id, start.no_way);
            return;
        }
        let path = match answer {
            Ok(None) => {
                self.no_way(&id, start.no_way);
                return;
            }
            Ok(Some(path)) => joined(path, question.from, (npc.x, npc.y)),
            Err(_) => None,
        };
        let Some(path) = path else {
            // No answer, or one for another place. The AI asks again in its
            // next pass; an order is asked again from here.
            if start.source == MotionPlanSource::Manual && start.tries > 1 {
                let again = RouteWish::start(npc, start.to).map(RouteWish::ordered);
                self.route_wishes.extend(again.map(|mut wish| {
                    if let Some(next) = &mut wish.start {
                        next.tries = start.tries - 1;
                    }
                    wish
                }));
                self.order_waits_for_route(&id);
            }
            self.follow_again(&id, start.no_way);
            return;
        };
        let mut actor = NpcNavigationState::from(&*npc);
        let route = NpcNavigationRoute::follow(&mut actor, &self.name, start.to, Some(path));
        npc.direction = actor.direction;
        npc.state = actor.state;
        if let Some(route) = route {
            self.install_npc_route_with_source(id, route, start.source);
        }
    }

    /// A companion that was to walk beside its owner has not set out: the
    /// next follow pass decides again.
    fn follow_again(&mut self, id: &str, no_way: NoWay) {
        if matches!(no_way, NoWay::Land(_)) {
            self.forget_follow_slot(id);
        }
    }

    fn no_way(&mut self, id: &str, no_way: NoWay) {
        match no_way {
            NoWay::Stay => (),
            NoWay::Land(slot) => self.land_beside_owner(id, slot),
            NoWay::Stand => {
                let index = self.npc_index.find_id_mut(&self.npcs, id);
                let Some(npc) = index.and_then(|index| self.npcs.get_mut(index)) else {
                    return;
                };
                if npc.state != EntityState::Stand {
                    npc.state = EntityState::Stand;
                    let view = npc_view(npc);
                    self.broadcast(S2cMsg::NpcChanged { npc: view });
                }
            }
        }
    }
}
