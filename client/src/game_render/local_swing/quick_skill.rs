//! A quick-bar or skill-window cast leaving through `ws_send`.
//!
//! Source `KmGame::UseQuickSkill` (GameClient GameMain.cpp:2279-2315) casts
//! only from NPC_STAND. While NPC_RUN it shortens the path to end at its
//! next point (`m_Path.m_Length = m_Index + 1`) and casts nothing; in any
//! other state (jump, magic) the press is ignored. `KmSpc::UseSkill`
//! (blade2 KmSpc.cpp:195-338) also refuses while NPC_MAGIC or while the
//! skill cools down, and `KmNpc::DoMagic` (KmNpc.cpp:371-413) faces the aim
//! point as it enters NPC_MAGIC.
//!
//! Sending a cast while the local Run continued made the server stand the
//! hero at its last accepted checkpoint and drop every later position, so
//! the hero ran on to the confirmation leash and froze there, out of step
//! with the server; a guessed 法术 for a cooling skill flashed until the
//! refusal arrived. The remake keeps one deliberate difference: a cast may
//! interrupt the server's repeating basic attack (the server owns that).

use bevy::prelude::Vec2;

use crate::movement_sync::Walker;
use crate::runtime::inbox;

/// What the press does locally.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum QuickSkillPress {
    /// Send the cast; `predict` starts the local 法术 opening.
    Cast { predict: bool },
    /// NPC_RUN: the Run ends at its next path point, nothing is sent.
    StopRun,
    /// Not NPC_STAND (jump, magic): nothing happens.
    Ignored,
}

/// The local state a quick-skill press is decided from.
#[derive(Clone, Copy, Debug)]
pub(crate) struct QuickSkillState {
    pub running: bool,
    pub jumping: bool,
    pub casting: bool,
    pub server_route: bool,
    pub mounted: bool,
    pub cooling: bool,
    pub swinging: bool,
}

pub(crate) fn decide(state: QuickSkillState) -> QuickSkillPress {
    if state.jumping || state.casting {
        return QuickSkillPress::Ignored;
    }
    // A server-owned (assistant/script) route is the server's to stop.
    if state.running && !state.server_route {
        return QuickSkillPress::StopRun;
    }
    QuickSkillPress::Cast {
        predict: !state.running && !state.mounted && !state.cooling && !state.swinging,
    }
}

fn state(
    walker: &Walker,
    world: &crate::ui::WorldSnapshot,
    casting: bool,
    skill_id: &str,
) -> QuickSkillState {
    QuickSkillState {
        running: walker.run_active
            || walker.moving
            || walker.target.is_some()
            || walker.path_waiting
            || walker.server_motion.is_some(),
        jumping: walker.jump.is_some(),
        casting,
        server_route: walker.server_motion.is_some(),
        mounted: world.char.mount,
        cooling: world
            .skills
            .iter()
            .any(|skill| skill.skill_id == skill_id && skill.cooldown > 0),
        swinging: !walker.act.is_empty(),
    }
}

/// Source `m_Path.m_Length = m_Index + 1`: keep the current path point as
/// the last one, so the Run stands there.
fn stop_at_next_point(walker: &mut Walker) {
    walker.waypoints.clear();
    walker.pending_source_destination = None;
    walker.pending = None;
    walker.pending_target = None;
    walker.pending_unrouted = false;
    if walker.target.is_none() {
        // Still waiting for its path: the Run never left this point.
        walker.path_waiting = false;
        walker.route_destination = None;
        walker.route_request = None;
    }
}

/// Decide whether a queued skill cast is sent, and start its local 法术.
/// Returns whether the cast goes to the server.
pub(crate) fn route_quick_skill(
    walker: &mut Walker,
    world: &crate::ui::WorldSnapshot,
    casting: bool,
    skill_id: &str,
    aim: (u16, u16),
) -> bool {
    match decide(state(walker, world, casting, skill_id)) {
        QuickSkillPress::Ignored => false,
        QuickSkillPress::StopRun => {
            stop_at_next_point(walker);
            false
        }
        QuickSkillPress::Cast { predict } => {
            if predict {
                let delta = Vec2::new(f32::from(aim.0), f32::from(aim.1)) - walker.pos;
                if delta.length() > 0.5 {
                    // DoMagic: m_Dir = GetDir(X, Y) on entering NPC_MAGIC.
                    let direction = xlqy_core::source_direction_from_vector(delta.x, delta.y);
                    walker.facing = crate::movement_sync::source_direction_vector(direction);
                }
                let mut pred = inbox::CAST_PREDICTION.lock().unwrap();
                pred.requested = true;
                pred.action = crate::player::warrior_ultimate_action(skill_id);
            }
            true
        }
    }
}

/// The skill a queued `cast`/`quickskill` names and the point it aims at
/// (`KmGame::UseQuickSkill`: the hovered object, else the mouse point), or
/// `None` when the action names no skill.
fn quick_skill_aim(
    world: &crate::ui::WorldSnapshot,
    action: &str,
    argument: &str,
    index: u64,
    cursor: &crate::action_dispatch::SkillCursor,
) -> Option<(String, (u16, u16))> {
    let skill_id = match action {
        "cast" if !argument.is_empty() => argument.to_owned(),
        "quickskill" => world
            .quick_skill_ids
            .get(usize::try_from(index).unwrap_or(usize::MAX))
            .filter(|skill_id| !skill_id.is_empty())?
            .clone(),
        _ => return None,
    };
    let hovered = cursor
        .hovered_id
        .as_deref()
        .and_then(|id| world.entities.iter().find(|entity| entity.id == id));
    let aim = xlqy_core::source_quick_skill_aim(world, &skill_id, hovered, cursor.point);
    Some((skill_id, (aim.x, aim.y)))
}

/// Whether `ws_send` sends a queued routed action. Skill casts go through
/// `route_quick_skill`; every other action (and a cast naming no skill,
/// which the dispatcher refuses visibly) is sent as before.
pub(crate) fn admit_routed(
    walker: &mut Walker,
    world: &crate::ui::WorldSnapshot,
    preparation: &crate::preparation_lifecycle::CastPreparation,
    (action, argument, index): (&str, &str, u64),
    cursor: &crate::action_dispatch::SkillCursor,
) -> bool {
    let Some((skill_id, aim)) = quick_skill_aim(world, action, argument, index, cursor) else {
        return true;
    };
    let casting = preparation.active.is_some() || preparation.actor_animation.is_active();
    route_quick_skill(walker, world, casting, &skill_id, aim)
}
