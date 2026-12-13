//! 挂机 batch 3 (design `docs/design/afk-quest-reward-design.md` §3.2,
//! §3.7; decision 1) and 每日任务 v2 (`docs/design/daily-tasks-v2.md`):
//! 每日任务, 材料收购, 活动任务 and 离线挂机结算
//! (`session::afk_requests` is the session side). The 仙侣助手 任务挂机
//! (automatic 循环任务 loop) was removed on 2026-11-23.
//!
//! Per-character durable state is `PlayerState::afk` (shared `afk` module,
//! versioned in the player save). Every reward goes through
//! [`crate::reward_grant::grant_reward`] and so lands in the reward ledger.
//! Docs: `docs/afk-quests-and-offline.md`.

pub(crate) mod activity;
mod activity_text;
pub(crate) mod commissions;
pub(crate) mod daily;
pub(crate) mod daily_declaration;
pub(crate) mod declaration;
pub(crate) mod offline;
pub(crate) mod status;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod activity_tests;
#[cfg(test)]
mod daily_tests;

use std::collections::HashMap;

use xlqy3_shared::models::{EntityInteraction, EntityKind, NpcInstance};

use self::daily_declaration::{DailyCatalogue, MaterialSkill, SpawnIndex};
use self::declaration::ActivityEvent;
use crate::world::World;

/// Process state of batch 3, one field of [`World`].
#[derive(Default)]
pub(crate) struct AfkRegistry {
    /// The validated 每日任务 declaration (`None` in bare test worlds).
    pub(crate) daily: Option<daily_declaration::DailyCatalogue>,
    /// Per-minute online efficiency baselines per character.
    pub(crate) rate_trackers: HashMap<String, offline::RateTracker>,
}

/// A fixed (non-temporary, unowned) spawn.
pub(crate) fn is_fixed_spawn(npc: &NpcInstance) -> bool {
    npc.temporary_lifetime_secs == 0 && npc.owner_name.is_empty()
}

pub(crate) fn is_enemy(npc: &NpcInstance) -> bool {
    npc.entity_kind == EntityKind::Enemy
        || matches!(
            npc.interaction,
            EntityInteraction::ActiveAttack | EntityInteraction::PassiveAttack
        )
}

/// The live spawns of public maps, for declaration validation.
pub(crate) struct WorldSpawns<'a>(pub(crate) &'a World);

impl WorldSpawns<'_> {
    fn on<'b>(&'b self, map: &str) -> impl Iterator<Item = &'b NpcInstance> {
        self.0
            .maps
            .get(map)
            .into_iter()
            .flat_map(|instance| &instance.npcs)
            .filter(|npc| is_fixed_spawn(npc))
    }
}

impl SpawnIndex for WorldSpawns<'_> {
    fn enemies(&self, map: &str, name: &str, level: u8) -> usize {
        self.on(map)
            .filter(|npc| {
                npc.template.name == name && npc.template.level == level && is_enemy(npc)
            })
            .count()
    }

    fn has_level(&self, map: &str, level: u8) -> bool {
        self.on(map).any(|npc| is_enemy(npc) && npc.template.level == level)
    }

    fn sources(&self, map: &str, name: &str, skill: MaterialSkill) -> usize {
        self.on(map)
            .filter(|npc| {
                npc.template.name == name
                    && match skill {
                        MaterialSkill::Peel => is_enemy(npc),
                        _ => npc.interaction == skill.interaction(),
                    }
            })
            .count()
    }

    fn enemy_level(&self, map: &str, name: &str) -> Option<u8> {
        self.on(map)
            .filter(|npc| npc.template.name == name && is_enemy(npc))
            .map(|npc| npc.template.level)
            .min()
    }

    fn yields(&self, skill: MaterialSkill, from: &str, material: &str) -> Option<u8> {
        let gathering = &self.0.source_gathering;
        let rule = gathering.rule(skill.interaction(), from)?;
        (rule.skill_id == skill.skill_id()
            && gathering.may_yield(skill.interaction(), from, material))
        .then_some(rule.required_level)
    }
}

/// Load the 每日任务 and 活动任务 declarations. Called after every public
/// map was spawned and the tower and trials were loaded; fails closed on an
/// invalid declaration.
pub(crate) fn load(world: &mut World, data_dir: &std::path::Path) -> anyhow::Result<()> {
    let daily = DailyCatalogue::load(data_dir, &world.data.items, &WorldSpawns(world))?;
    let mut activities = declaration::ActivityCatalogue::load(data_dir, &world.data.items)?;
    // A goal of a system this server does not run is not offered at all.
    let (tower, trials) = (world.dungeons.tower.is_some(), world.dungeons.trials.is_some());
    activities.tasks.retain(|task| match task.event {
        ActivityEvent::TowerFloorClear => tower,
        ActivityEvent::BeastValleyRun | ActivityEvent::WindTerraceRun => trials,
        ActivityEvent::WeekActivity => true,
    });
    tracing::info!(
        kills = daily.kills.len(),
        materials = daily.materials.len(),
        activity_tasks = activities.tasks.len(),
        "Loaded daily task and activity task declarations"
    );
    world.data_mut().afk_display =
        Some(std::sync::Arc::new(activity::build_display(&daily, &activities)));
    world.afk.daily = Some(daily);
    Ok(())
}
