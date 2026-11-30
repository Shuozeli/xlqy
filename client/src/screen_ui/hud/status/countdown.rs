//! Local one-second countdown for the top-left skill-effect strip.
//!
//! The server sends the complete strip on every `S2cStateUpdate` (each
//! effect's remaining seconds included). Between updates the client keeps
//! counting down the way `KmMenu::UpdateBeSkill` / `KmUseSkillList::Update`
//! do once per second, so a delayed packet never freezes the green numbers.
use xlqy_core::{StatusEffect, StatusEffectKind};

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct StatusCountdown {
    effects: Vec<StatusEffect>,
    observed_at: f64,
}

impl StatusCountdown {
    /// Rebase the countdown whenever the server projection changes.
    pub(crate) fn observe(&mut self, effects: &[StatusEffect], now: f64) {
        if self.effects != effects {
            self.effects = effects.to_vec();
            self.observed_at = now;
        }
    }

    /// Entries still on screen at `now`, each with the number `DrawUse` pens.
    ///
    /// `m_BeSkillList`/`m_SysSkillList` delete an entry in the same tick its
    /// counter reaches zero, whereas `KmUseSkillList::Update` runs before the
    /// decrement and therefore leaves a self skill showing `0` for one more
    /// second. A server entry that already arrived at zero stays until the
    /// next update replaces it.
    pub(crate) fn visible(&self, now: f64) -> Vec<(StatusEffect, i32)> {
        let elapsed = (now - self.observed_at).max(0.0).floor() as i32;
        self.effects
            .iter()
            .filter_map(|effect| {
                let remaining = effect.remaining_seconds - elapsed;
                let shown = match effect.kind {
                    StatusEffectKind::SelfSkill => remaining >= 0,
                    _ => remaining > 0 || elapsed == 0,
                };
                shown.then(|| (effect.clone(), remaining.max(0)))
            })
            .collect()
    }
}
