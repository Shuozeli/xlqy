//! 挂机 batch 3 (design `docs/design/afk-quest-reward-design.md` §3.2,
//! §3.3 每日委托, §3.7; decision 1): 每日委托, 活动任务 and 离线挂机结算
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
pub(crate) mod declaration;
pub(crate) mod offline;
pub(crate) mod status;

#[cfg(test)]
mod activity_tests;
#[cfg(test)]
mod tests;

use std::collections::HashMap;

use xlqy3_shared::models::{EntityInteraction, EntityKind, NpcInstance};

use crate::world::World;

/// Process state of batch 3, one field of [`World`].
#[derive(Default)]
pub(crate) struct AfkRegistry {
    /// The validated 每日委托 declaration (`None` in bare test worlds).
    pub(crate) commissions: Option<declaration::CommissionCatalogue>,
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

pub(crate) fn is_gather_node(npc: &NpcInstance) -> bool {
    npc.interaction == EntityInteraction::Gather
}

/// The live spawns of public maps, for declaration validation.
pub(crate) struct WorldSpawns<'a>(pub(crate) &'a World);

impl declaration::SpawnIndex for WorldSpawns<'_> {
    fn spawns(&self, map: &str, name: &str, kind: declaration::EntryKind) -> bool {
        self.0.maps.get(map).is_some_and(|instance| {
            instance.npcs.iter().any(|npc| {
                npc.template.name == name
                    && is_fixed_spawn(npc)
                    && match kind {
                        declaration::EntryKind::Kill => is_enemy(npc),
                        declaration::EntryKind::Gather => is_gather_node(npc),
                    }
            })
        })
    }
}

/// Load the 每日委托 and 活动任务 declarations. Called after every public
/// map was spawned; fails closed on an invalid declaration.
pub(crate) fn load(world: &mut World, data_dir: &std::path::Path) -> anyhow::Result<()> {
    let commissions =
        declaration::CommissionCatalogue::load(data_dir, &world.data.items, &WorldSpawns(world))?;
    let activities = declaration::ActivityCatalogue::load(data_dir, &world.data.items)?;
    world.data_mut().afk_display = Some(std::sync::Arc::new(activity::build_display(
        &commissions,
        &activities,
    )));
    tracing::info!(
        tiers = commissions.tiers.len(),
        activity_tasks = activities.tasks.len(),
        "Loaded daily commission and activity task declarations"
    );
    world.afk.commissions = Some(commissions);
    Ok(())
}
