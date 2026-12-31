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
use xlqy_core::SkillAim;
use xlqy_movement::cast::CastRefusal;
pub(crate) use xlqy_movement::cast::{
    decide, stop_at_next_point, QuickSkillPress, QuickSkillState,
};

use crate::movement_sync::Walker;
use crate::runtime::inbox;

fn state(
    walker: &Walker,
    world: &crate::ui::WorldSnapshot,
    casting: bool,
    skill_id: &str,
) -> QuickSkillState {
    let cooling = world
        .skills
        .iter()
        .any(|skill| skill.skill_id == skill_id && skill.cooldown > 0);
    QuickSkillState::of(walker, world.char.mount, cooling, casting)
}

/// [`xlqy_movement::cast::check_cost_and_target`] of a hero at `hero` who aims
/// at `aim`.
pub(crate) fn check_cost_and_target(
    world: &crate::ui::WorldSnapshot,
    skill_id: &str,
    hero: Vec2,
    aim: &SkillAim,
) -> Result<(), CastRefusal> {
    let hero = (hero.x.round() as i64, hero.y.round() as i64);
    let target = (!aim.target_id.is_empty()).then(|| (i64::from(aim.x), i64::from(aim.y)));
    xlqy_movement::cast::check_cost_and_target(world, skill_id, hero, target)
}

/// Whether the cast may leave: `KmSpc::UseSkill` returns before `DoMagic` when
/// the skill cannot be paid for or lacks its target, so the hero neither turns
/// nor starts 法术, and the player reads why.
fn may_cast(
    walker: &Walker,
    world: &crate::ui::WorldSnapshot,
    skill_id: &str,
    aim: &SkillAim,
) -> bool {
    let Err(refusal) = check_cost_and_target(world, skill_id, walker.pos, aim) else {
        return true;
    };
    if let Some(world) = inbox::FBS_WORLD.lock().unwrap().as_mut() {
        xlqy_core::action_feedback::record_local_rejection(world, refusal.kind());
    }
    false
}

/// Decide whether a queued skill cast is sent, and start its local 法术.
/// Returns whether the cast goes to the server.
pub(crate) fn route_quick_skill(
    walker: &mut Walker,
    world: &crate::ui::WorldSnapshot,
    casting: bool,
    skill_id: &str,
    aim: &SkillAim,
) -> bool {
    match decide(state(walker, world, casting, skill_id)) {
        QuickSkillPress::Ignored => false,
        // The desktop keeps the source two-press rule
        // (`RunningPress::Source`): the stop alone, no queued cast.
        QuickSkillPress::StopThenCast => {
            stop_at_next_point(walker);
            false
        }
        QuickSkillPress::Cast { .. } if !may_cast(walker, world, skill_id, aim) => false,
        QuickSkillPress::Cast { predict } => {
            if predict {
                let delta = Vec2::new(f32::from(aim.x), f32::from(aim.y)) - walker.pos;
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
) -> Option<(String, SkillAim)> {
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
    let aim = xlqy_core::source_quick_skill_aim_with_locked(
        world,
        &skill_id,
        hovered,
        cursor.locked_target_id.as_deref(),
        cursor.point,
    );
    Some((skill_id, aim))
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
    if world.on_sale {
        return false;
    }
    let casting = preparation.active.is_some() || preparation.actor_animation.is_active();
    route_quick_skill(walker, world, casting, &skill_id, &aim)
}

/// Whether `ws_send` sends a queued typed command. Right-click `UseSkill`
/// shares the exact `KmGame::UseQuickSkill` / `route_quick_skill` state gate
/// as F1-F10 (`stop_at_next_point` while running, ignore while jumping or
/// casting, immediate facing + `CAST_PREDICTION` when standing).
pub(crate) fn admit_typed(
    walker: &mut Walker,
    world: &crate::ui::WorldSnapshot,
    preparation: &crate::preparation_lifecycle::CastPreparation,
    command: &xlqy_app::ClientCommand,
) -> bool {
    let xlqy_app::ClientCommand::UseSkill {
        skill_id,
        target_id,
        target_x,
        target_y,
        ..
    } = command
    else {
        return true;
    };
    if world.on_sale || skill_id.trim().is_empty() {
        return false;
    }
    let casting = preparation.active.is_some() || preparation.actor_animation.is_active();
    let aim = SkillAim {
        target_id: target_id.clone(),
        x: *target_x,
        y: *target_y,
    };
    route_quick_skill(walker, world, casting, skill_id, &aim)
}
