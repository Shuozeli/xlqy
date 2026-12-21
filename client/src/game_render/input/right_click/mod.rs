use bevy::prelude::Vec2;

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
    /// Every populated candidate slot is currently cooling down; refuse locally.
    AllCoolingDown,
    /// No skill occupies any candidate slot.
    Empty,
}

enum SlotReadiness {
    Empty,
    CoolingDown,
    Unavailable(String),
    Ready(String),
}

fn slot_readiness(world: &xlqy_core::WorldSnapshot, slot: usize) -> SlotReadiness {
    let Some(skill_id) = world
        .quick_skill_ids
        .get(slot)
        .map(String::as_str)
        .map(str::trim)
        .filter(|id| !id.is_empty())
    else {
        return SlotReadiness::Empty;
    };
    let entry = world.skills.iter().find(|s| s.skill_id == skill_id);
    if entry.is_some_and(|e| e.cooldown > 0) {
        return SlotReadiness::CoolingDown;
    }
    if !world.skills.is_empty() && entry.is_none_or(|e| e.level <= 0) {
        return SlotReadiness::Unavailable(skill_id.to_owned());
    }
    if let Some(def) = world.skill_defs.iter().find(|d| d.skill_id == skill_id) {
        if matches!(
            def.automation.activation,
            xlqy_core::SkillActivation::Passive | xlqy_core::SkillActivation::LifeOperation
        ) {
            return SlotReadiness::Unavailable(skill_id.to_owned());
        }
        let level_idx = entry
            .map(|e| e.level)
            .unwrap_or(1)
            .checked_sub(1)
            .and_then(|i| usize::try_from(i).ok());
        if let Some(lv) = level_idx.and_then(|i| def.levels.get(i)) {
            let short = [
                (world.char.mana, lv.mana),
                (world.char.thew, lv.thew),
                (world.char.life, lv.life),
                (world.char.dander, lv.dander),
            ]
            .into_iter()
            .any(|(pool, cost)| pool[1] > 0 && cost > 0 && pool[0] < cost);
            if short {
                return SlotReadiness::Unavailable(skill_id.to_owned());
            }
        }
    }
    SlotReadiness::Ready(skill_id.to_owned())
}

/// Select which quick-bar skill right-click should cast:
/// - When `current_slot` is in F1..=F6 (`0..6`), ALWAYS check `current_slot`
///   first (so the moment its cooldown resets, right-click returns to it and
///   resets `next_cursor = None`). If `current_slot` is cooling down or cannot
///   be cast, round-robin through the remaining F1..=F6 slots after `rr_cursor`.
/// - When `current_slot` is in F7..=F10 (`6..10`), stay strictly on that slot.
pub(super) fn pick_skill_slot(
    current_slot: u8,
    rr_cursor: Option<u8>,
    world: &xlqy_core::WorldSnapshot,
) -> RightClickSkillPick {
    let primary = usize::from(current_slot);
    if primary >= ROTATION_SLOTS {
        return match slot_readiness(world, primary) {
            SlotReadiness::Ready(skill_id) | SlotReadiness::Unavailable(skill_id) => {
                RightClickSkillPick::Cast {
                    slot: current_slot,
                    skill_id,
                    next_cursor: None,
                }
            }
            SlotReadiness::CoolingDown => RightClickSkillPick::AllCoolingDown,
            SlotReadiness::Empty => RightClickSkillPick::Empty,
        };
    }

    // 1. Primary slot always has top priority ("当前技能冷却reset了还回到第一个").
    let primary_status = slot_readiness(world, primary);
    if let SlotReadiness::Ready(skill_id) = primary_status {
        return RightClickSkillPick::Cast {
            slot: current_slot,
            skill_id,
            next_cursor: None,
        };
    }

    // 2. Primary is cooling/unavailable/empty: round-robin remaining F1..=F6.
    let after = usize::from(rr_cursor.unwrap_or(current_slot)) % ROTATION_SLOTS;
    let mut any_cooling = matches!(primary_status, SlotReadiness::CoolingDown);
    let mut first_unavailable: Option<(u8, String)> = match primary_status {
        SlotReadiness::Unavailable(skill_id) => Some((current_slot, skill_id)),
        _ => None,
    };
    for offset in 1..=ROTATION_SLOTS {
        let slot = (after + offset) % ROTATION_SLOTS;
        if slot == primary {
            continue;
        }
        match slot_readiness(world, slot) {
            SlotReadiness::Ready(skill_id) => {
                return RightClickSkillPick::Cast {
                    slot: slot as u8,
                    skill_id,
                    next_cursor: Some(slot as u8),
                };
            }
            SlotReadiness::CoolingDown => any_cooling = true,
            SlotReadiness::Unavailable(skill_id) => {
                if first_unavailable.is_none() {
                    first_unavailable = Some((slot as u8, skill_id));
                }
            }
            SlotReadiness::Empty => {}
        }
    }

    if any_cooling {
        RightClickSkillPick::AllCoolingDown
    } else if let Some((slot, skill_id)) = first_unavailable {
        RightClickSkillPick::Cast {
            slot,
            skill_id,
            next_cursor: None,
        }
    } else {
        RightClickSkillPick::Empty
    }
}

/// Build the `UseSkill` command for a resolved `skill_id` at the hovered
/// entity, else the locked skill/combat target (`m_Spc.m_Npc`), else the
/// clicked world point.
pub(super) fn skill_command_for_id(
    skill_id: &str,
    world: &xlqy_core::WorldSnapshot,
    cursor_world: Vec2,
    selected: Option<&xlqy_core::Entity>,
    locked_target_id: Option<&str>,
) -> Option<xlqy_app::ClientCommand> {
    let skill_id = skill_id.trim();
    if skill_id.is_empty() {
        return None;
    }
    let point = (
        source_coordinate(cursor_world.x),
        source_coordinate(cursor_world.y),
    );
    let aim = xlqy_core::source_quick_skill_aim_with_locked(
        world,
        skill_id,
        selected,
        locked_target_id,
        Some(point),
    );
    Some(xlqy_app::ClientCommand::UseSkill {
        skill_id: skill_id.to_owned(),
        target_id: aim.target_id,
        target_x: aim.x,
        target_y: aim.y,
        client_action_id: 0,
    })
}

/// Reproduce `KmGame::OnMouseDown(mbRight)` + `UseQuickSkill(m_UseSkill)` with
/// XLQY 3.0 F1..=F6 priority round-robin fallback while cooling down.
#[cfg(test)]
pub(super) fn skill_command(
    current_slot: u8,
    world: &xlqy_core::WorldSnapshot,
    cursor_world: Vec2,
    selected: Option<&xlqy_core::Entity>,
    locked_target_id: Option<&str>,
) -> Option<xlqy_app::ClientCommand> {
    let RightClickSkillPick::Cast { skill_id, .. } = pick_skill_slot(current_slot, None, world)
    else {
        return None;
    };
    skill_command_for_id(&skill_id, world, cursor_world, selected, locked_target_id)
}

fn source_coordinate(value: f32) -> u16 {
    value.round().clamp(0.0, f32::from(u16::MAX)) as u16
}

#[cfg(test)]
mod tests;
