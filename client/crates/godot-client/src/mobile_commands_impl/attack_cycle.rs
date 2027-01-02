//! Mobile attack-button F1–F6 skill-cycle mode (mirrors PC right-click rotation).
//!
//! When enabled (`MobileRuntimeState::attack_skill_cycle`), tapping or holding
//! the mobile attack button cycles across configured F1–F6 quick slots (`0..6`),
//! skipping empty, cooling-down, unlearned, passive/life, unaffordable, or
//! out-of-range skills, advancing the round-robin cursor on every cast so
//! skills rotate rather than repeating slot 1, and falling back to normal attack
//! when no F1–F6 skill can fire.

use bevy::prelude::Vec2;
use xlqy_movement::cast::{check_cost_and_target, learned, CastRefusal};

use super::{movement::resolve_mobile_attack_target, MobileRuntimeState};
use crate::{ui, Actions, Walker};

/// F1..=F6 (indices `0..6`) participate in mobile attack-key skill cycling.
/// F7..=F10 remain utility slots (buffs/catch).
pub(super) const ROTATION_SLOTS: usize = 6;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CyclePick {
    pub slot: u8,
    pub skill_id: String,
    pub aim: xlqy_core::SkillAim,
}

pub(super) fn set_enabled(state: &mut MobileRuntimeState, enabled: bool) {
    state.attack_skill_cycle = enabled;
    if !enabled {
        state.attack_skill_cycle_cursor = None;
    }
}

fn slot_skill(world: &ui::WorldSnapshot, slot: usize) -> Option<&str> {
    let skill_id = world.quick_skill_ids.get(slot)?.trim();
    (!skill_id.is_empty()).then_some(skill_id)
}

fn cooling_down(world: &ui::WorldSnapshot, skill_id: &str) -> bool {
    world
        .skills
        .iter()
        .any(|skill| skill.skill_id == skill_id && skill.cooldown > 0)
}

fn fallback_point(hero_pos: Vec2, facing: Vec2) -> (u16, u16) {
    let dir = facing.normalize_or_zero();
    let step = if dir.length_squared() > 0.0 {
        dir * 64.0
    } else {
        Vec2::new(64.0, 0.0)
    };
    let ahead = hero_pos + step;
    (
        ahead.x.round().clamp(0.0, f32::from(u16::MAX)) as u16,
        ahead.y.round().clamp(0.0, f32::from(u16::MAX)) as u16,
    )
}

fn check_candidate(
    world: &ui::WorldSnapshot,
    skill_id: &str,
    hero_pos: Vec2,
    aim: &xlqy_core::SkillAim,
) -> Result<(), CastRefusal> {
    if cooling_down(world, skill_id) {
        return Err(CastRefusal::CoolingDown { remaining_ms: 0 });
    }
    if !world.skills.is_empty() && learned(world, skill_id) < 1 {
        return Err(CastRefusal::NotLearned);
    }
    if world.skill_defs.iter().any(|definition| {
        definition.skill_id == skill_id
            && matches!(
                definition.automation.activation,
                xlqy_core::SkillActivation::Passive | xlqy_core::SkillActivation::LifeOperation
            )
    }) {
        return Err(CastRefusal::NotCastable);
    }
    let hero = (hero_pos.x.round() as i64, hero_pos.y.round() as i64);
    let target = (!aim.target_id.is_empty()).then(|| (i64::from(aim.x), i64::from(aim.y)));
    check_cost_and_target(world, skill_id, hero, target)
}

/// Pick the next ready skill across F1..=F6 (`0..6`), starting strictly after
/// `cursor` (or at F1 when `cursor` is `None`) so consecutive taps/holds cycle
/// through all ready skills instead of repeating slot 1.
pub(super) fn pick_cycle_slot(
    cursor: Option<u8>,
    world: &ui::WorldSnapshot,
    hero_pos: Vec2,
    facing: Vec2,
    target: Option<&ui::Entity>,
    locked_target_id: Option<&str>,
) -> Option<CyclePick> {
    let start = cursor.map_or(0, |c| (usize::from(c) + 1) % ROTATION_SLOTS);
    let ahead = fallback_point(hero_pos, facing);
    for offset in 0..ROTATION_SLOTS {
        let slot = (start + offset) % ROTATION_SLOTS;
        let Some(skill_id) = slot_skill(world, slot) else {
            continue;
        };
        let aim = xlqy_core::source_quick_skill_aim_with_locked(
            world,
            skill_id,
            target,
            locked_target_id,
            Some(ahead),
        );
        if check_candidate(world, skill_id, hero_pos, &aim).is_ok() {
            return Some(CyclePick {
                slot: slot as u8,
                skill_id: skill_id.to_owned(),
                aim,
            });
        }
    }
    None
}

/// Handle a mobile `"attack"` press when F1–F6 skill-cycle mode is active.
/// Returns `true` when handled (cast, queued, or blocked by dead/vending/jump),
/// or `false` to fall back cleanly to normal attack.
pub(super) fn execute(
    state: &mut MobileRuntimeState,
    world: &ui::WorldSnapshot,
    model: &mut ui::UiModel,
    walker: &mut Walker,
    actions: &mut Actions,
) -> bool {
    if !state.attack_skill_cycle {
        return false;
    }
    if world.char.dead {
        return true;
    }
    if world.on_sale {
        model.chat_notice = Some(xlqy_core::tr!("摆摊时不能使用技能").into());
        return true;
    }
    if walker.jump.is_some() {
        return true;
    }

    let hero_pos = if walker.have_pos {
        walker.pos
    } else {
        Vec2::new(world.char.x as f32, world.char.y as f32)
    };
    let target = resolve_mobile_attack_target(world, model.locked_target_id.as_deref(), hero_pos);
    if let Some(entity) = target {
        model.locked_target_id = Some(entity.id.clone());
        crate::world_scene::publish_combat_object(world, entity, actions);
    }

    let Some(pick) = pick_cycle_slot(
        state.attack_skill_cycle_cursor,
        world,
        hero_pos,
        walker.facing,
        target,
        model.locked_target_id.as_deref(),
    ) else {
        return false;
    };

    if walker.moving || walker.run_active {
        if state.queued_quick_skill.is_none() {
            state.attack_skill_cycle_cursor = Some(pick.slot);
            model.current_quick_skill = pick.slot;
            xlqy_movement::cast::stop_at_next_point(walker);
            state.queued_quick_skill = Some(u32::from(pick.slot));
        }
        return true;
    }

    state.attack_skill_cycle_cursor = Some(pick.slot);
    model.current_quick_skill = pick.slot;
    actions.push_typed(xlqy_app::ClientCommand::UseSkill {
        skill_id: pick.skill_id,
        target_id: pick.aim.target_id,
        target_x: pick.aim.x,
        target_y: pick.aim.y,
        client_action_id: 0,
    });
    true
}
