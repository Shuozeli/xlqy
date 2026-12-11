//! The top-left skill-effect strip of the Windows client (`KmMenu::Draw`).
//!
//! The source keeps three client lists, drawn left to right from (10, 20) in
//! 32 px columns, each with 20 slots (`Menu.cpp:131-133`):
//!
//! 1. `GpSpc->m_UseSkillList` — non-attack skills the player cast on itself
//!    (`KmNpc.cpp:875-879`), laid out head first (oldest leftmost).
//! 2. `m_BeSkillList` — skills other players or monsters landed on the player
//!    (`NM_SPC_BEMAGICEFFECT` → `KmMenu::NewBeSkill`), laid out tail first
//!    (newest leftmost, `Menu.cpp:165-176`).
//! 3. `m_SysSkillList` — 双倍经验 and similar timed account flags
//!    (`KmMenu::NewSysSkill`), also tail first.
//!
//! The server owns every countdown in this remake, so this projection emits
//! the three lists already in their on-screen order together with each
//! icon's `DrawUseHint` lines.

mod hint;
#[cfg(test)]
mod tests;

use crate::skills::SkillCatalogue;
use xlqy3_shared::models::{ActiveStatusEffect, PlayerState, StatusEffectKind};

/// `Init(10, 20, 32, 30, 1, 20)`: one row of 20 rectangles per list.
pub(crate) const SOURCE_LIST_CAPACITY: usize = 20;

fn self_skill_ids(player: &PlayerState) -> Vec<String> {
    let mut emitted = std::collections::HashSet::new();
    let mut owned_ids = Vec::new();
    for skill_id in &player.effects.active_skill_order {
        if player.effects.active_skills.contains_key(skill_id) && emitted.insert(skill_id.clone()) {
            owned_ids.push(skill_id.clone());
        }
    }
    for skill in &player.skills {
        if player.effects.active_skills.contains_key(&skill.skill_id)
            && emitted.insert(skill.skill_id.clone())
        {
            owned_ids.push(skill.skill_id.clone());
        }
    }
    let mut unplaced = player
        .effects
        .active_skills
        .keys()
        .filter(|skill_id| !emitted.contains(*skill_id))
        .cloned()
        .collect::<Vec<_>>();
    unplaced.sort();
    owned_ids.extend(unplaced);
    owned_ids
}

/// `m_BeSkillList` in draw order: the relayout walks `GetTail()` →
/// `GetPrev()`, so the most recently appended identity takes rect 0.
fn received_skill_ids(player: &PlayerState) -> Vec<String> {
    let mut ids = player
        .effects
        .received_skill_order
        .iter()
        .filter(|skill_id| player.effects.received_skills.contains_key(*skill_id))
        .cloned()
        .collect::<Vec<_>>();
    let mut unplaced = player
        .effects
        .received_skills
        .keys()
        .filter(|skill_id| !ids.contains(skill_id))
        .cloned()
        .collect::<Vec<_>>();
    unplaced.sort();
    ids.extend(unplaced);
    ids.reverse();
    ids
}

/// Complete strip projection carried by every `S2cStateUpdate`.
pub(crate) fn snapshot(
    player: &PlayerState,
    catalogue: &SkillCatalogue,
) -> Vec<ActiveStatusEffect> {
    let mut result = Vec::new();
    for skill_id in self_skill_ids(player)
        .into_iter()
        .take(SOURCE_LIST_CAPACITY)
    {
        let remaining_seconds = player.effects.active_skills[&skill_id];
        let level = player
            .skills
            .iter()
            .find(|skill| skill.skill_id == skill_id)
            .map_or(0, |skill| skill.level);
        result.push(ActiveStatusEffect {
            kind: StatusEffectKind::SelfSkill,
            hint: hint::skill_lines(catalogue, &skill_id, level),
            effect_id: skill_id,
            level,
            remaining_seconds,
        });
    }

    for skill_id in received_skill_ids(player)
        .into_iter()
        .take(SOURCE_LIST_CAPACITY)
    {
        let Some(status) = player.effects.received_skills.get(&skill_id) else {
            continue;
        };
        result.push(ActiveStatusEffect {
            kind: StatusEffectKind::ReceivedSkill,
            hint: hint::skill_lines(catalogue, &skill_id, status.level),
            effect_id: skill_id,
            level: status.level,
            remaining_seconds: status.remaining_seconds,
        });
    }

    // `NewSysSkill` builds a bare KmSkill whose DispName is the flag name and
    // whose function is BASIC, so its hint is that single name line.
    let mut system = Vec::new();
    for (flag_index, name) in crate::source_flags::STATUS_FLAGS {
        let remaining_seconds = player.clocks.source_flags[flag_index];
        if remaining_seconds <= 0 {
            continue;
        }
        system.push(ActiveStatusEffect {
            kind: StatusEffectKind::System,
            effect_id: format!("source-flag/{flag_index}"),
            level: 0,
            remaining_seconds,
            hint: vec![name.to_string()],
        });
    }
    result.extend(system.into_iter().take(SOURCE_LIST_CAPACITY));
    result
}
