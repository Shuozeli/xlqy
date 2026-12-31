//! Live XLQY 3.0 server coordinator tying together all config-driven 3.0
//! systems with zero orphaned modules:
//! - Hot-reloadable `v3_config` (`data/v3/*.json`)
//! - 90-minute 华中 「灵气潮汐」 broadcast tick & HUD 「天时灵气看板」
//! - Live World Boss scheduler (individual highest-damage ownership, clickable
//!   walk-only coord announcements, fixed Boss guaranteed 神器, rare Boss
//!   random-special-affix upgradable mounts)
//! - Monster kill dispatch (`v3_loot` + 6 传世神兽 passives + `V3InfiniteBag`)
//! - 0% tax traditional stall transfer (preserving live 24h enchant & pet-bound 灵泉)
//! - `天兽令` gacha pull (120/25 transparent hard pity)
//! - Weekly Sunday 24:00 通天塔 Ranking mail settlement & fresh v3 SQLite persistence.

mod boss_notice;
mod equipment;
mod gear;
mod hand_over;
pub(crate) mod kept_bosses;
mod kills;
mod mount_bosses;
mod pets;
mod records;
mod session_action;
pub use gear::Wearer;
pub(crate) use gear::{ordinary_equipment, refresh_enchants, GearTable};
pub(crate) use session_action::dungeon_page;
mod stalls;
mod titles;
mod tower;
mod wire_pieces;
mod wire_state;
pub(crate) use wire_pieces::{piece_stamp, wire_piece};

use std::collections::BTreeMap;

use rand::Rng;
use xlqy3_shared::models::{AscClass, PlayerState};
use xlqy3_shared::v3::bag::{
    build_equip_stall_tooltip, settle_v3_trade, StallTooltipView, V3InfiniteBag,
};
use xlqy3_shared::v3::codec::{
    V3ActionKind, V3AffixWire, V3CombatPowerWire, V3DailyCapWire, V3EquipFilterWire,
    V3EquipItemWire, V3GachaOutcomeWire, V3MapRecWire, V3RealmOptionWire, V3StackItemWire,
    V3StateWire, V3TideMapWire, V3TitleEntryWire, V3TitleMilestoneWire, V3TowerRankRowWire,
};
use xlqy3_shared::v3::combat_power::{
    assess_map_for_cp, build_map_recommendations, compute_combat_power,
    underpower_combat_multipliers, CombatPowerBreakdown, CombatPowerInput, MapDifficultyStatus,
};
use xlqy3_shared::v3::config::{EquipTier, MapTrack};
use xlqy3_shared::v3::currency::credit_money;
use xlqy3_shared::v3::dungeons_ranking::{
    ranking_tier, sort_tower_ranking, tower_floor_reward, TowerRankingEntry,
};
use xlqy3_shared::v3::dynamic_rates::{build_sky_board_snapshot, SkyBoardSnapshot};
use xlqy3_shared::v3::economy_cycle::{
    cap_kind_for_rare_consumable, execute_alchemy_craft, execute_filter_purify_with_money,
    execute_material_repair_tier, DailyCoreCapKind, DailyCoreCapTracker,
};
use xlqy3_shared::v3::equipment::{
    price_temp_enchant, RecycleSummary, TempEnchantReceipt, V3EquipmentItem,
};
use xlqy3_shared::v3::pets_gacha::{active_mythic_passive, pull_beast_token, GachaRewardTier};
use xlqy3_shared::v3::titles::{
    compute_effective_titles, equip_title, prune_expired_titles, unlock_title, PlayerTitleState,
    TitleUnlockOutcome,
};
use xlqy3_shared::v3::world_boss::{
    effective_boss_respawn_ms, format_boss_spawn_announcement, roll_fixed_boss_loot,
    roll_rare_world_boss_loot, BossDamageLedger, FixedBossLoot, MountBossLoot,
    RareWorldBossLoot,
};

use crate::v3_config;
use crate::v3_loot::{
    luck_tide_broadcast_message, resolve_monster_kill_loot, MonsterKillLootOutcome,
};
use crate::v3_store::{TowerHistory, V3PlayerRecord, V3Unsaved};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BossKind {
    Fixed,
    Rare,
    /// It exists for its mount (`mount_bosses`).
    Mount,
}

#[derive(Debug, Clone)]
pub struct LiveBossInstance {
    pub boss_id: String,
    pub name: String,
    pub map_name: String,
    pub coord: [i32; 2],
    pub kind: BossKind,
    pub alive: bool,
    pub next_spawn_ms: u64,
    pub damage_ledger: BossDamageLedger,
}

#[derive(Debug, Clone)]
pub enum BossKillOutcome {
    Fixed {
        owner: String,
        loot: FixedBossLoot,
    },
    Rare {
        owner: String,
        loot: RareWorldBossLoot,
    },
    Mount {
        owner: String,
        loot: MountBossLoot,
    },
}

/// Authoritative XLQY 3.0 runtime service held by the server.
pub struct V3RuntimeService {
    /// What the next save writes ([`crate::world::World::save_v3_changes`]).
    pub(crate) unsaved: V3Unsaved,
    /// The account of every character whose record was read from storage, or
    /// found missing there. Only their records are saved: anything else
    /// would replace a record nobody has read. `None`: there is no storage.
    owners: Option<BTreeMap<String, String>>,
    pub last_tide_window: Option<u64>,
    pub next_rare_wave_ms: Option<u64>,
    pub bosses: BTreeMap<String, LiveBossInstance>,
    pub next_equip_uid: u64,
    pub players: BTreeMap<String, V3PlayerRecord>,
    /// The bag of everybody who has none yet.
    empty_bag: crate::item_ledger::Bag,
    gear: GearTable,
    /// Who played since the server started, for what is made for one of them
    /// who is away ([`Self::wearer`]).
    seen: BTreeMap<String, Wearer>,
    pub last_gacha_rewards: BTreeMap<String, String>,
    /// The number of each character's last pull in this run of the server.
    pub gacha_pull_seqs: BTreeMap<String, u64>,
    /// The highest of them ([`Self::next_gacha_pull_seq`]).
    last_gacha_pull_seq: u64,
    pub last_gacha_batches: BTreeMap<String, Vec<V3GachaOutcomeWire>>,
    pub tower_week_cache: BTreeMap<String, Vec<TowerRankingEntry>>,
    /// Stacks and units that found no room in the ordinary bag
    /// (`hand_over`), by character.
    left_over: BTreeMap<String, (usize, u64)>,
}

impl V3RuntimeService {
    /// Without storage: for tools and tests.
    pub fn without_storage() -> Self {
        Self::new(TowerHistory::default(), None)
    }

    pub(crate) fn with_storage(history: TowerHistory) -> Self {
        Self::new(history, Some(BTreeMap::new()))
    }

    fn new(history: TowerHistory, owners: Option<BTreeMap<String, String>>) -> Self {
        Self {
            unsaved: V3Unsaved::default(),
            owners,
            last_tide_window: None,
            next_rare_wave_ms: None,
            bosses: BTreeMap::new(),
            next_equip_uid: 10_000,
            players: BTreeMap::new(),
            empty_bag: Default::default(),
            gear: GearTable::default(),
            seen: BTreeMap::new(),
            last_gacha_rewards: BTreeMap::new(),
            gacha_pull_seqs: BTreeMap::new(),
            last_gacha_pull_seq: 0,
            last_gacha_batches: BTreeMap::new(),
            tower_week_cache: history.weeks,
            left_over: BTreeMap::new(),
        }
    }

    /// The number of a new pull. A client shows a result only when its number
    /// is higher than the last one it saw, and it stays open over a restart
    /// and a change of the character. So all characters share one rising
    /// number, and the clock carries it over a restart: pulls never come
    /// faster than one per millisecond for long.
    ///
    /// In one run no number comes twice, whatever the clock does. Set back
    /// between two runs, it gives lower numbers: a client that stayed open
    /// shows no results until the clock is past the old time or it restarts.
    fn next_gacha_pull_seq(&mut self, now_ms: u64) -> u64 {
        self.last_gacha_pull_seq = now_ms.max(self.last_gacha_pull_seq.saturating_add(1));
        self.last_gacha_pull_seq
    }

    pub fn sky_board(&self, now_ms: u64) -> SkyBoardSnapshot {
        let cfg = v3_config::current();
        build_sky_board_snapshot(now_ms, &cfg.dynamic_rates)
    }

    /// Periodic server tick:
    /// 1. Rotates 90-min 华中 「灵气潮汐」 and emits server-wide broadcast on change.
    /// 2. Spawns any due fixed/rare World Bosses and emits clickable coord broadcasts.
    pub fn tick<R: Rng + ?Sized>(&mut self, now_ms: u64, rng: &mut R) -> Vec<String> {
        let cfg = v3_config::current();
        let mut broadcasts = Vec::new();

        // 1. Luck Tide rotation broadcast
        let board = build_sky_board_snapshot(now_ms, &cfg.dynamic_rates);
        if self.last_tide_window != Some(board.luck_tide.window_index) {
            self.last_tide_window = Some(board.luck_tide.window_index);
            broadcasts.push(luck_tide_broadcast_message(now_ms));
        }

        // 2. Initialize & spawn due World Bosses
        for fb in &cfg.world_bosses.fixed_bosses {
            let entry = self
                .bosses
                .entry(fb.id.clone())
                .or_insert_with(|| LiveBossInstance {
                    boss_id: fb.id.clone(),
                    name: fb.name.clone(),
                    map_name: fb.map_name.clone(),
                    coord: fb.spawn_points[0],
                    kind: BossKind::Fixed,
                    alive: false,
                    next_spawn_ms: now_ms,
                    damage_ledger: BossDamageLedger::default(),
                });
            if !entry.alive && now_ms >= entry.next_spawn_ms {
                let pt = fb.spawn_points[rng.gen_range(0..fb.spawn_points.len())];
                entry.coord = pt;
                entry.alive = true;
                entry.damage_ledger = BossDamageLedger::default();
                broadcasts.push(format_boss_spawn_announcement(
                    &fb.name,
                    &fb.map_name,
                    pt,
                    false,
                ));
                self.unsaved.bosses = true;
            }
        }
        if cfg.world_bosses.simultaneous_rare_wave {
            let wave_due = self.next_rare_wave_ms.map_or(true, |t| now_ms >= t);
            if wave_due && !cfg.world_bosses.rare_world_bosses.is_empty() {
                let mut spawned_maps = Vec::new();
                let mut wave_lines = Vec::new();
                for rb in &cfg.world_bosses.rare_world_bosses {
                    let entry =
                        self.bosses
                            .entry(rb.id.clone())
                            .or_insert_with(|| LiveBossInstance {
                                boss_id: rb.id.clone(),
                                name: rb.name.clone(),
                                map_name: rb.map_name.clone(),
                                coord: rb.spawn_points[0],
                                kind: BossKind::Rare,
                                alive: false,
                                next_spawn_ms: now_ms,
                                damage_ledger: BossDamageLedger::default(),
                            });
                    if !entry.alive {
                        let pt = rb.spawn_points[rng.gen_range(0..rb.spawn_points.len())];
                        entry.coord = pt;
                        entry.alive = true;
                        entry.damage_ledger = BossDamageLedger::default();
                        spawned_maps.push(rb.map_name.clone());
                        wave_lines.push(format_boss_spawn_announcement(
                            &rb.name,
                            &rb.map_name,
                            pt,
                            true,
                        ));
                    }
                }
                let wave_mins = cfg.world_bosses.rare_wave_interval_minutes.max(
                    cfg.world_bosses
                        .rare_world_bosses
                        .first()
                        .map(|b| b.respawn_minutes)
                        .unwrap_or(240),
                );
                self.next_rare_wave_ms = Some(now_ms.saturating_add(effective_boss_respawn_ms(
                    wave_mins,
                    board.period.boss_respawn_mult,
                )));
                self.unsaved.bosses = true;
                if !spawned_maps.is_empty() {
                    broadcasts.push(xlqy3_shared::tr!(
                        "【全服稀有大Boss齐刷】{} 只稀有大Boss已同时降临 {}！",
                        spawned_maps.len(),
                        spawned_maps.join("、")
                    ));
                    broadcasts.extend(wave_lines);
                }
            }
        } else {
            for rb in &cfg.world_bosses.rare_world_bosses {
                let entry = self
                    .bosses
                    .entry(rb.id.clone())
                    .or_insert_with(|| LiveBossInstance {
                        boss_id: rb.id.clone(),
                        name: rb.name.clone(),
                        map_name: rb.map_name.clone(),
                        coord: rb.spawn_points[0],
                        kind: BossKind::Rare,
                        alive: false,
                        next_spawn_ms: now_ms,
                        damage_ledger: BossDamageLedger::default(),
                    });
                if !entry.alive && now_ms >= entry.next_spawn_ms {
                    let pt = rb.spawn_points[rng.gen_range(0..rb.spawn_points.len())];
                    entry.coord = pt;
                    entry.alive = true;
                    entry.damage_ledger = BossDamageLedger::default();
                    broadcasts.push(format_boss_spawn_announcement(
                        &rb.name,
                        &rb.map_name,
                        pt,
                        true,
                    ));
                    self.unsaved.bosses = true;
                }
            }
        }
        self.tick_mount_bosses(now_ms, rng, &mut broadcasts);

        broadcasts
    }
}

/// Compute a player's authoritative physics-linear XLQY 3.0 Combat Power breakdown
/// from their live combat stats, equipped V3 affixes/enchants, active pet/mount, and titles.
pub fn compute_player_combat_power(
    player: &PlayerState,
    effective: Option<crate::effects::EffectivePlayerStats>,
    rec: Option<&V3PlayerRecord>,
    now_ms: u64,
) -> CombatPowerBreakdown {
    let cfg = v3_config::current();
    let (
        phys_atk,
        mag_atk,
        phys_def,
        mag_def,
        life_max,
        acc,
        dodge,
        elem_atk,
        elem_def,
        crit_bonus,
    ) = if let Some(eff) = effective {
        (
            eff.attack.physical,
            eff.attack.magical,
            eff.defence.physical,
            eff.defence.magical,
            eff.life_max,
            eff.accuracy,
            eff.dodge,
            eff.attack.fire + eff.attack.lightning + eff.attack.ice + eff.attack.poison,
            eff.defence.fire + eff.defence.lightning + eff.defence.ice + eff.defence.poison,
            eff.critical_bonus,
        )
    } else {
        (
            player.phys_atk,
            player.magic_atk,
            player.phys_def,
            player.magic_def,
            player.life_max,
            player.accuracy,
            player.dodge,
            player.fire_atk + player.lightning_atk + player.ice_atk + player.poison_atk,
            player.fire_def + player.lightning_def + player.ice_def + player.poison_def,
            0,
        )
    };

    // Count equipped V3 innate gold affixes, active 24h enchants, pet tier & mount tier.
    let mut gold_affix_count = 0u32;
    let mut active_24h_enchants = 0u32;
    let mut pet_score = 0u64;
    let mut mount_score = 0u64;
    let lifesteal_pct = player.perks.lifesteal_pct;
    let mut dmg_reduce_pct = player.perks.damage_reduce_pct;
    let boss_dmg_pct = player.perks.boss_damage_pct;

    for (slot_idx, slot) in player.inventory.equip.iter().enumerate() {
        let Some(item) = slot else { continue };
        gold_affix_count += item
            .innate_affixes
            .iter()
            .filter(|affix| affix.is_gold)
            .count() as u32;
        if item.v3_enchant_expires_ms > now_ms && !item.v3_enchant_label.is_empty() {
            active_24h_enchants += 1;
        }
        // Equipment quality/star contribution even for native gear slots (0..=7).
        if slot_idx <= 7 {
            let cls = item.item_class.max(0) as u32;
            let ench = item.enchant.max(0) as u32;
            if cls >= 4 {
                gold_affix_count = gold_affix_count.saturating_add(1);
            }
            if ench >= 9 {
                dmg_reduce_pct += 1.5;
            }
        }
        // Mount slot (index 8)
        if slot_idx == 8 {
            let tier_base = match item.item_class.max(0) {
                0 => 400,
                1 => 900,
                2 => 2_200,
                3 => 5_500,
                _ => 12_000,
            };
            mount_score = mount_score
                .saturating_add(tier_base)
                .saturating_add(u64::from(item.enchant.max(0) as u32) * 350);
        }
        // Pet slot (index 9)
        if slot_idx == 9 {
            let mut p_base: u64 = match item.item_class.max(0) {
                0 => 400,
                1 => 1_000,
                2 => 2_400,
                3 => 6_000,
                _ => 14_000,
            };
            p_base = p_base.saturating_add(u64::from(item.pet_level.max(0) as u32) * 45);
            if active_mythic_passive(&item.name, &cfg.pets_gacha).is_some() {
                p_base = p_base.saturating_add(10_000);
            }
            pet_score = pet_score.saturating_add(p_base);
        }
    }

    // Include V3 infinite bag active enchants if equipped slot mirrors haven't synced yet.
    if let Some(r) = rec {
        let bag_enchants = r
            .bag
            .equip_bag
            .iter()
            .filter(|e| e.temp_enchant.as_ref().is_some_and(|t| t.is_active(now_ms)))
            .count() as u32;
        active_24h_enchants = active_24h_enchants.max(bag_enchants.min(4));
    }

    let title_owned = rec.map_or(0, |r| r.titles.owned.len() as u64);
    let title_score = title_owned * 280
        + (player.title_bonuses.attack_pct.max(0.0) * 180.0) as u64
        + (player.title_bonuses.defense_pct.max(0.0) * 140.0) as u64;

    compute_combat_power(&CombatPowerInput {
        level: player.level,
        phys_atk,
        mag_atk,
        phys_def,
        mag_def,
        life_max,
        accuracy: acc,
        dodge,
        elem_atk,
        elem_def,
        crit_pct: 5.0 + f64::from(crit_bonus.max(0)),
        lifesteal_pct,
        dmg_reduce_pct,
        boss_dmg_pct,
        gold_affix_count,
        active_24h_enchants,
        pet_score,
        mount_title_score: mount_score.saturating_add(title_score),
    })
}

/// Fast combat-loop lookup for `(outgoing_mult, incoming_mult)` map difficulty pressure.
pub fn map_underpower_multipliers(
    player: &PlayerState,
    effective: crate::effects::EffectivePlayerStats,
) -> (f64, f64) {
    let cfg = v3_config::current();
    let policy = cfg.policy_for_map(&player.map);
    if !policy.scale_monsters || policy.recommended_cp_min == 0 {
        return (1.0, 1.0);
    }
    let cp = compute_player_combat_power(player, Some(effective), None, 0);
    underpower_combat_multipliers(cp.total_cp, &policy, &cfg.map_policy.underpower_pressure)
}

#[cfg(test)]
mod gacha_number_tests;
#[cfg(test)]
mod gear_tests;
#[cfg(test)]
mod hand_over_tests;
#[cfg(test)]
mod kills_tests;
#[cfg(test)]
mod repair_tests;
#[cfg(test)]
mod tests;
