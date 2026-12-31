//! The next swing of a repeated basic attack.
//!
//! Whether the source client AI swings again after a basic attack: the
//! player's `TYPE_SPC` loop (blade2/src/KmNpc.cpp:1074-1086) calls
//! `DoWithObject` inside the strict 64x32 box; otherwise the swing goes on
//! from where the actor stands when the target is in a neighbouring cell or
//! no route leads closer (KmNpc.cpp:255-262). Only that last question needs
//! a route, so a worker answers it and the swing is step two.

use super::outgoing::Outgoing;
use super::{begin_basic_attack_cycle_in, clear_basic_attack, Out, BASIC_ATTACK_IDLE};
use crate::passability::{CELL_HEIGHT, CELL_WIDTH};
use crate::workers::NotReady;
use crate::world::route_planning::RouteQuestion;
use crate::world::worker_steps::Asker;
use crate::world::{player_entity_id, LaterStep, StepReply, World};
use anyhow::Result;
use std::time::Instant;
use xlqy3_shared::models::PlayerState;

/// May a swing begin where the attacker stands? [`SwingFrom::Anywhere`] for
/// the first one, which its own checks cover.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SwingFrom {
    Anywhere,
    /// A repeated swing that is near enough, or cannot get nearer.
    Here,
    /// A repeated swing whose attacker has to walk first.
    Nearer,
}

/// Where the target of a repeated swing is, for a player, monster or summon.
fn target_position(world: &World, player: &PlayerState, target_id: &str) -> Option<(u16, u16)> {
    world
        .maps
        .get(&player.map)
        .and_then(|map| map.find_npc(target_id))
        .map(|npc| (npc.x, npc.y))
        .or_else(|| {
            world
                .online
                .values()
                .find(|other| other.map == player.map && player_entity_id(&other.name) == target_id)
                .map(|other| (other.x, other.y))
        })
}

/// `Ok` when no route is needed to know; otherwise the route to ask for.
fn known(world: &World, player: &PlayerState, target_id: &str) -> Result<SwingFrom, RouteQuestion> {
    // An assistant decides every second whether to step nearer.
    if world
        .assistant_runtimes
        .get(&player.name)
        .is_some_and(|runtime| runtime.fights(target_id))
        && world
            .maps
            .get(&player.map)
            .is_some_and(|map| map.find_npc(target_id).is_some())
    {
        return Ok(SwingFrom::Here);
    }
    let Some(target) = target_position(world, player, target_id) else {
        // The ordinary checks refuse it.
        return Ok(SwingFrom::Here);
    };
    let (dx, dy) = (player.x.abs_diff(target.0), player.y.abs_diff(target.1));
    if dx < crate::world::SOURCE_BASIC_ATTACK_APPROACH_X
        && dy < crate::world::SOURCE_BASIC_ATTACK_APPROACH_Y
    {
        return Ok(SwingFrom::Here);
    }
    if !world.data.passability.contains_map(&player.map) {
        return Ok(SwingFrom::Nearer);
    }
    Err(RouteQuestion {
        map: player.map.clone(),
        from: (player.x, player.y),
        to: target,
        over_low: player.is_mounted(),
    })
}

fn cells(question: &RouteQuestion) -> [(u16, u16); 2] {
    [question.from, question.to].map(|(x, y)| (x / CELL_WIDTH, y / CELL_HEIGHT))
}

/// Swing again at `target_id`, now or as soon as a worker knows whether a
/// route leads closer. `true` when it has begun.
pub(super) fn begin(
    world: &mut World,
    player: &mut PlayerState,
    target_id: &str,
    now: Instant,
    writer: &mut Out,
) -> Result<bool> {
    let question = match known(world, player, target_id) {
        Ok(from) => {
            return begin_basic_attack_cycle_in(target_id, from, now, player, world, writer);
        }
        Err(question) => question,
    };
    let then = {
        let (name, target_id, question) =
            (player.name.clone(), target_id.to_owned(), question.clone());
        move |world: &mut World, answer: Result<bool, NotReady>| {
            let step = LaterStep::Use(Box::new(move |world, player| {
                go_on(world, player, &target_id, &question, answer)
            }));
            world.mailboxes.later.post(&name, step);
        }
    };
    let (data, asked) = (std::sync::Arc::clone(&world.data), question.clone());
    // `true`: a route leads closer.
    let job = move || {
        asked
            .answer(&data.passability)
            .is_some_and(|path| path.waypoints.len() > 1)
    };
    let asker = Asker::Swing(player.name.clone());
    if let Err((answer, _)) = world.ask_worker(asker, 0, job, then) {
        return begin_basic_attack_cycle_in(target_id, from(answer), now, player, world, writer);
    }
    // Still attacking it. Whatever ends the attack meanwhile clears this.
    player.basic_attack_target = target_id.to_owned();
    Ok(false)
}

/// Without an answer the swing goes on: its target is in reach of the hit,
/// and no answer does not mean that the attacker has to walk.
fn from(answer: Result<bool, NotReady>) -> SwingFrom {
    match answer {
        Ok(true) => SwingFrom::Nearer,
        Ok(false) | Err(_) => SwingFrom::Here,
    }
}

/// Step two. Anything the player has done in between comes first.
fn go_on(
    world: &mut World,
    player: &mut PlayerState,
    target_id: &str,
    question: &RouteQuestion,
    answer: Result<bool, NotReady>,
) -> StepReply {
    if player.basic_attack_target != target_id || player.basic_attack_phase != BASIC_ATTACK_IDLE {
        return StepReply::default();
    }
    clear_basic_attack(player);
    if player.dead
        || player.move_running
        || player.pending_skill_cast.is_some()
        || player.pending_resource_action.is_some()
    {
        return StepReply::default();
    }
    let now = world.simulation_clock.now();
    let mut out = Out::new();
    let begun = match known(world, player, target_id) {
        // Somebody moved: the answer is about another place.
        Err(asked) if asked.map != question.map || cells(&asked) != cells(question) => {
            begin(world, player, target_id, now, &mut out)
        }
        Err(_) => {
            begin_basic_attack_cycle_in(target_id, from(answer), now, player, world, &mut out)
        }
        Ok(from) => begin_basic_attack_cycle_in(target_id, from, now, player, world, &mut out),
    };
    if let Err(error) = begun {
        tracing::warn!(player = %player.name, %error, "a repeated swing failed");
    }
    StepReply {
        messages: messages(out.take()),
        changed: false,
    }
}

fn messages(parts: Vec<Outgoing>) -> Vec<xlqy3_shared::models::S2cMsg> {
    let mut messages = Vec::new();
    for part in parts {
        match part {
            Outgoing::Message(message) => messages.push(message),
            Outgoing::Batch(parts) => messages.extend(self::messages(parts)),
            Outgoing::MapEvent(_) | Outgoing::Encoded(_) | Outgoing::V3State(_) => {
                debug_assert!(false, "a swing answers with messages");
            }
        }
    }
    messages
}
