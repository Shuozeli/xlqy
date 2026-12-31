use bevy::prelude::Vec2;
use xlqy_movement::cast::{learned, CastRefusal};

use crate::game_render::local_swing::check_cost_and_target;

mod player_menu;
pub(super) use player_menu::popmenu;

/// F1..=F6 (indices `0..6`) participate in right-click priority round-robin.
/// F7..=F10 remain utility slots (buffs/catch) and stay pinned when selected.
pub(super) const ROTATION_SLOTS: usize = 6;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum RightClickSkillPick {
    /// Cast `skill_id` from quick-bar `slot`, and store `next_cursor` in
    /// `model.right_click_rr_cursor` (`None` when the primary slot itself cast).
    Cast {
        slot: u8,
        skill_id: String,
        next_cursor: Option<u8>,
    },
    /// No candidate can be cast now, and why the first of them (the selected
    /// slot, unless it is empty) cannot.
    Refused(CastRefusal),
    /// No skill occupies any candidate slot.
    Empty,
}

/// Where a right click points.
#[derive(Clone, Copy, Default)]
pub(super) struct Aim<'a> {
    /// The hero's position now.
    pub hero: Vec2,
    pub cursor_world: Vec2,
    pub selected: Option<&'a xlqy_core::Entity>,
    pub locked_target_id: Option<&'a str>,
}

impl Aim<'_> {
    /// The aim of `skill_id`: the hovered entity, else the locked skill/combat
    /// target (`m_Spc.m_Npc`), else the clicked world point.
    fn of(&self, world: &xlqy_core::WorldSnapshot, skill_id: &str) -> xlqy_core::SkillAim {
        let point = (
            source_coordinate(self.cursor_world.x),
            source_coordinate(self.cursor_world.y),
        );
        xlqy_core::source_quick_skill_aim_with_locked(
            world,
            skill_id,
            self.selected,
            self.locked_target_id,
            Some(point),
        )
    }

    /// Build the `UseSkill` command for a picked `skill_id`.
    pub fn command(
        &self,
        world: &xlqy_core::WorldSnapshot,
        skill_id: &str,
    ) -> xlqy_app::ClientCommand {
        let aim = self.of(world, skill_id);
        xlqy_app::ClientCommand::UseSkill {
            skill_id: skill_id.to_owned(),
            target_id: aim.target_id,
            target_x: aim.x,
            target_y: aim.y,
            client_action_id: 0,
        }
    }
}

fn slot_skill(world: &xlqy_core::WorldSnapshot, slot: usize) -> Option<&str> {
    let skill_id = world.quick_skill_ids.get(slot)?.trim();
    (!skill_id.is_empty()).then_some(skill_id)
}

fn cooling_down(world: &xlqy_core::WorldSnapshot, skill_id: &str) -> bool {
    world
        .skills
        .iter()
        .any(|skill| skill.skill_id == skill_id && skill.cooldown > 0)
}

/// Whether `skill_id` can be cast at `aim` now.
fn check(
    world: &xlqy_core::WorldSnapshot,
    skill_id: &str,
    aim: &Aim<'_>,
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
    check_cost_and_target(world, skill_id, aim.hero, &aim.of(world, skill_id))
}

/// Select which quick-bar skill right-click should cast:
/// - When `current_slot` is in F1..=F6 (`0..6`), ALWAYS check `current_slot`
///   first (so the moment it can be cast again, right-click returns to it and
///   resets `next_cursor = None`). If it cannot be cast now (cooling down, no
///   target, too far, too expensive), round-robin through the remaining
///   F1..=F6 slots after `rr_cursor`, skipping those that cannot either.
/// - When `current_slot` is in F7..=F10 (`6..10`), stay strictly on that slot.
pub(super) fn pick_skill_slot(
    current_slot: u8,
    rr_cursor: Option<u8>,
    world: &xlqy_core::WorldSnapshot,
    aim: &Aim<'_>,
) -> RightClickSkillPick {
    let primary = usize::from(current_slot);
    let cast = |slot: usize, skill_id: &str, next_cursor| RightClickSkillPick::Cast {
        slot: slot as u8,
        skill_id: skill_id.to_owned(),
        next_cursor,
    };
    if primary >= ROTATION_SLOTS {
        return match slot_skill(world, primary) {
            None => RightClickSkillPick::Empty,
            Some(skill_id) if cooling_down(world, skill_id) => {
                RightClickSkillPick::Refused(CastRefusal::CoolingDown { remaining_ms: 0 })
            }
            Some(skill_id) => cast(primary, skill_id, None),
        };
    }

    let after = usize::from(rr_cursor.unwrap_or(current_slot)) % ROTATION_SLOTS;
    let others = (1..=ROTATION_SLOTS)
        .map(|offset| (after + offset) % ROTATION_SLOTS)
        .filter(|slot| *slot != primary);
    let mut refusal = None;
    // The selected slot always comes first ("当前技能冷却reset了还回到第一个").
    for slot in std::iter::once(primary).chain(others) {
        let Some(skill_id) = slot_skill(world, slot) else {
            continue;
        };
        match check(world, skill_id, aim) {
            Ok(()) => return cast(slot, skill_id, (slot != primary).then_some(slot as u8)),
            Err(reason) => _ = refusal.get_or_insert(reason),
        }
    }
    refusal.map_or(RightClickSkillPick::Empty, RightClickSkillPick::Refused)
}

/// Reproduce `KmGame::OnMouseDown(mbRight)` + `UseQuickSkill(m_UseSkill)` with
/// XLQY 3.0 F1..=F6 priority round-robin.
#[cfg(test)]
pub(super) fn skill_command(
    current_slot: u8,
    world: &xlqy_core::WorldSnapshot,
    cursor_world: Vec2,
    selected: Option<&xlqy_core::Entity>,
    locked_target_id: Option<&str>,
) -> Option<xlqy_app::ClientCommand> {
    let aim = Aim {
        hero: Vec2::new(world.char.x as f32, world.char.y as f32),
        cursor_world,
        selected,
        locked_target_id,
    };
    let RightClickSkillPick::Cast { skill_id, .. } =
        pick_skill_slot(current_slot, None, world, &aim)
    else {
        return None;
    };
    Some(aim.command(world, &skill_id))
}

fn source_coordinate(value: f32) -> u16 {
    value.round().clamp(0.0, f32::from(u16::MAX)) as u16
}

#[cfg(test)]
mod tests;
