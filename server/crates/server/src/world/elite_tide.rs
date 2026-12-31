//! 灵气潮汐: on its two maps the clock of a dead elite runs faster.
//!
//! The clock itself is sped up, not the time an elite gets when it dies: a
//! tide lasts 90 minutes and a blue elite rests six hours, so most elites a
//! tide can bring back died before it began.

use super::MapInstance;
use xlqy3_shared::models::{EntityKind, EntityState};
use xlqy3_shared::v3::dynamic_rates::{resolve_luck_tide, LuckTideSnapshot};

pub(super) fn current(now_ms: u64) -> LuckTideSnapshot {
    resolve_luck_tide(now_ms, &crate::v3_config::current().dynamic_rates)
}

impl MapInstance {
    /// Runs with every `secs` seconds of the lifecycle pass, before it.
    pub(super) fn hasten_dead_elites(&mut self, tide: &LuckTideSnapshot, now_ms: u64, secs: u32) {
        if !tide.is_map_active(&self.name) {
            return;
        }
        let extra = tide.extra_elite_secs(now_ms / 1_000, secs);
        let dead_elites = self.npcs.iter_mut().filter(|npc| {
            npc.entity_kind == EntityKind::Enemy
                && npc.template.source_class > 0
                && npc.state == EntityState::Dead
        });
        for npc in dead_elites {
            npc.relive_timer = npc.relive_timer.saturating_sub(extra);
        }
    }
}

#[cfg(test)]
#[path = "elite_tide_tests.rs"]
mod tests;
