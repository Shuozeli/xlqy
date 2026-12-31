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

/// The live spawns of public maps, for declaration validation. When a public
/// map is lazily unpopulated at startup, its blueprint is instantiated into a
/// short-lived cache for the duration of `afk::load` and dropped immediately
/// afterward so unvisited maps stay unloaded in memory.
pub(crate) struct WorldSpawns<'a> {
    world: &'a World,
    lazy_cache: std::cell::RefCell<HashMap<String, Vec<NpcInstance>>>,
}

impl<'a> WorldSpawns<'a> {
    pub(crate) fn new(world: &'a World) -> Self {
        Self {
            world,
            lazy_cache: std::cell::RefCell::new(HashMap::new()),
        }
    }

    /// The fixed spawns of `map` that `keep` accepts.
    fn on<R>(
        &self,
        map: &str,
        keep: impl Fn(&NpcInstance) -> bool,
        f: impl FnOnce(&mut dyn Iterator<Item = &NpcInstance>) -> R,
    ) -> R {
        let run = |npcs: &[NpcInstance]| {
            f(&mut npcs.iter().filter(|npc| is_fixed_spawn(npc) && keep(npc)))
        };
        let Some(instance) = self.world.maps.get(map) else {
            return run(&[]);
        };
        let mut cache = self.lazy_cache.borrow_mut();
        let npcs = cache.entry(map.to_string()).or_insert_with(|| {
            self.world
                .data
                .source_map_npcs
                .instantiate_map(
                    map,
                    &self.world.data.npc_templates,
                    &self.world.data.passability,
                    false,
                    &mut rand::thread_rng(),
                )
                .unwrap_or_default()
        });
        if npcs.is_empty() {
            // A test world's own monsters.
            return run(&instance.npcs);
        }
        run(npcs)
    }
}

impl SpawnIndex for WorldSpawns<'_> {
    fn enemies(&self, map: &str, name: &str, level: u8) -> usize {
        self.on(
            map,
            |npc| npc.template.name == name && npc.template.level == level && is_enemy(npc),
            |found| found.count(),
        )
    }

    fn has_level(&self, map: &str, level: u8) -> bool {
        self.on(
            map,
            |npc| is_enemy(npc) && npc.template.level == level,
            |found| found.next().is_some(),
        )
    }

    fn sources(&self, map: &str, name: &str, skill: MaterialSkill) -> usize {
        self.on(
            map,
            |npc| {
                npc.template.name == name
                    && match skill {
                        MaterialSkill::Peel => is_enemy(npc),
                        _ => npc.interaction == skill.interaction(),
                    }
            },
            |found| found.count(),
        )
    }

    fn enemy_level(&self, map: &str, name: &str) -> Option<u8> {
        self.on(
            map,
            |npc| npc.template.name == name && is_enemy(npc),
            |found| found.map(|npc| npc.template.level).min(),
        )
    }

    fn yields(&self, skill: MaterialSkill, from: &str, material: &str) -> Option<u8> {
        let gathering = &self.world.source_gathering;
        let rule = gathering.rule(skill.interaction(), from)?;
        (rule.skill_id == skill.skill_id()
            && gathering.may_yield(skill.interaction(), from, material))
        .then_some(rule.required_level)
    }
}

/// Load the 每日任务 and 活动任务 declarations. Called after every public
/// map was registered and the tower and trials were loaded; fails closed on an
/// invalid declaration.
pub(crate) fn load(world: &mut World, data_dir: &std::path::Path) -> anyhow::Result<()> {
    let mut daily = DailyCatalogue::load(data_dir, &world.data.items, &WorldSpawns::new(world))?;
    let v3 = crate::v3_config::current();
    daily.follow_map_levels(|map| {
        let policy = v3.policy_for_map(map);
        policy
            .scale_monsters
            .then(|| u8::try_from(policy.monster_target_level).unwrap_or(u8::MAX))
    });
    let mut activities = declaration::ActivityCatalogue::load(data_dir, &world.data.items)?;
    // A goal of a system this server does not run is not offered at all.
    let (tower, trials) = (world.dungeons.tower.is_some(), world.dungeons.trials.is_some());
    activities.tasks.retain(|task| match task.event {
        ActivityEvent::TowerFloorClear => tower,
        ActivityEvent::BeastValleyRun | ActivityEvent::WindTerraceRun => trials,
        ActivityEvent::DungeonRun => tower || trials,
        ActivityEvent::WeekActivity
        | ActivityEvent::CentralEliteKill
        | ActivityEvent::WorldBossKill
        | ActivityEvent::MaterialDelivery => true,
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
