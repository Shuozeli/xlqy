//! Whether an ATTACK/LOWER skill that reached a player left anything on it.
//!
//! The source tells the client about every such skill
//! (`NM_SPC_BEMAGICEFFECT`), and `KmMenu::NewBeSkill` then loads the icon's
//! full duration again, also when the slow or root itself was refused because
//! one was still in force. There that hardly shows: the next hit slows again
//! as soon as the first slow is over. Here a slow or root is followed by some
//! seconds of immunity, so a player under attack kept the icon of a slow that
//! had ended.

use super::*;

/// Outcome of the slow, root, faint and lowered values of one skill.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct StatusOutcome {
    /// The player's state is different now, a cleared faint included.
    pub changed: bool,
    /// At least one status of this skill took hold.
    pub landed: bool,
}

impl StatusOutcome {
    pub(super) fn land(&mut self) {
        self.changed = true;
        self.landed = true;
    }
}

/// Whether the level has any status to leave on a player. A skill that only
/// does damage has none.
pub(super) fn carries_status(template: &SkillTemplate, level: &SkillLevel) -> bool {
    let control =
        effect(level, "speed") < 0 || effect(level, "fixup") > 0 || effect(level, "faint") > 0;
    control || (template.func == "6" && lowers_values(level))
}

fn lowers_values(level: &SkillLevel) -> bool {
    let attack = level.attack.clone().unwrap_or_default();
    let defend = level.defend.clone().unwrap_or_default();
    [
        attack.phys,
        defend.phys,
        attack.magic,
        defend.magic,
        level.stat_bonus.bonus_accuracy,
        level.stat_bonus.bonus_dodge,
        effect(level, "accuracy"),
        effect(level, "dodge"),
    ]
    .into_iter()
    .any(|value| value < 0)
}

#[cfg(test)]
mod tests;
