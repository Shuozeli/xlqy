//! The living world bosses as monsters of their maps.
//!
//! A boss looks and moves like an ordinary monster of its map and is as
//! strong as `map_policy.json` makes a map's own boss; only its life is
//! declared apart (`world_bosses.json`), because many players fight for the
//! highest damage on it.

use super::World;
use crate::v3_service::{BossKind, LiveBossInstance};
use std::sync::Arc;
use xlqy3_shared::models::{
    EntityInteraction::{ActiveAttack, PassiveAttack},
    EntityKind, EntityState, NpcInstance,
};
use xlqy3_shared::v3::combat_power::scale_monster_for_map;
use xlqy3_shared::v3::config::MapPolicyEntry;

const ID_PREFIX: &str = "v3_boss_";
/// A map's own boss, for `scale_monster_for_map`.
const MAP_BOSS: u8 = 3;
/// What a map's own boss pays, in ordinary monsters.
const EXP_TIMES: i64 = 15;

impl World {
    /// Put every living world boss of this map where the broadcast
    /// `[地图名 (x, y)]` says it is.
    pub fn sync_v3_world_bosses_on_map(&mut self, map_id: &str) {
        let bosses = self.v3.bosses.values();
        let alive: Vec<_> = bosses
            .filter(|boss| boss.alive && boss.map_name == map_id)
            .cloned()
            .collect();
        let Some(map) = self.maps.get_mut(map_id).filter(|map| map.populated) else {
            return;
        };
        for boss in alive {
            let id = format!("{ID_PREFIX}{}", boss.boss_id);
            if map.npcs.iter().any(|npc| npc.id == id && npc.hp > 0) {
                continue;
            }
            let figure = figure_of(&boss);
            let mut kin = map.npcs.iter().filter(|npc| is_ordinary(npc));
            let chosen = kin.clone().find(|npc| npc.template.name == figure);
            let Some(kin) = chosen.or_else(|| kin.next()).cloned() else {
                return;
            };
            map.retain_npcs(|npc| npc.id != id);
            tracing::info!(map = map_id, boss = %boss.name, at = ?boss.coord, "world boss");
            map.push_npc(raise(kin, id, &boss));
        }
    }
}

pub(super) fn is_world_boss(npc: &NpcInstance) -> bool {
    npc.id.starts_with(ID_PREFIX)
}

fn is_ordinary(npc: &NpcInstance) -> bool {
    npc.entity_kind == EntityKind::Enemy
        && npc.hp > 0
        && npc.template.source_class == 0
        && matches!(npc.interaction, PassiveAttack | ActiveAttack)
        && !npc.id.starts_with("v3_wild_pet_")
}

/// The monster of its map whose figure `boss` has; empty when any will do.
fn figure_of(boss: &LiveBossInstance) -> String {
    let config = crate::v3_config::current();
    let mut declared = config.world_bosses.mount_bosses.iter();
    declared.find(|mount| mount.id == boss.boss_id).map_or_else(String::new, |mount| mount.looks_like.clone())
}

/// `kin`, an ordinary monster of the map, made into the boss.
fn raise(mut kin: NpcInstance, id: String, boss: &LiveBossInstance) -> NpcInstance {
    let config = crate::v3_config::current();
    let policy = config.policy_for_map(&boss.map_name);
    let bosses = &config.world_bosses;
    let life_times = match boss.kind {
        BossKind::Fixed => bosses.fixed_boss_life,
        BossKind::Rare => bosses.rare_boss_life,
        BossKind::Mount => {
            let mut declared = bosses.mount_bosses.iter();
            declared.find(|mount| mount.id == boss.boss_id).map_or(bosses.fixed_boss_life, |mount| mount.life)
        }
    };
    let (x, y) = (boss.coord[0] as u16, boss.coord[1] as u16);
    (kin.x, kin.y) = (x, y);
    (kin.home_x, kin.home_y) = (x, y);
    (kin.anchor_x, kin.anchor_y) = (x, y);
    kin.id = id.clone();
    kin.spawn_id = id;
    kin.relive_timer = 0;
    kin.state = EntityState::Stand;
    let template = Arc::make_mut(&mut kin.template);
    let ordinary_life = match policy.scale_monsters {
        true => policy.normal_monster_hp,
        false => template.life_max,
    };
    strengthen(template, &policy, &boss.name);
    template.life_max = ordinary_life.saturating_mul(life_times).max(1);
    template.name = boss.name.clone();
    template.source_class = if boss.kind == BossKind::Fixed { 2 } else { 3 };
    kin.hp = template.life_max;
    kin
}

fn strengthen(template: &mut xlqy3_shared::models::NpcTemplate, policy: &MapPolicyEntry, name: &str) {
    let strong = scale_monster_for_map(
        policy,
        &crate::v3_config::current().map_policy.monster_offence,
        MAP_BOSS,
        name,
        template.level,
        template.life_max,
        template.phys_atk,
        template.magic_atk,
        template.phys_def,
        template.magic_def,
        template.accuracy,
        template.dodge,
        // The kin's are within the limits of its map already.
        [0; 4],
        template.exp_reward,
    );
    template.level = strong.level;
    template.phys_atk = strong.phys_atk;
    template.magic_atk = strong.magic_atk;
    template.phys_def = strong.phys_def;
    template.magic_def = strong.magic_def;
    template.accuracy = strong.accuracy;
    template.dodge = strong.dodge;
    // The kin's reward has its map's factor already.
    template.exp_reward = template.exp_reward.saturating_mul(EXP_TIMES);
}

#[cfg(test)]
#[path = "world_bosses_tests.rs"]
mod tests;
