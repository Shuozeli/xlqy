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

use std::collections::BTreeMap;

use rand::Rng;
use xlqy3_shared::models::{AscClass, PlayerState};
use xlqy3_shared::v3::bag::{
    build_equip_stall_tooltip, settle_v3_trade, ItemCategory, StallTooltipView, V3InfiniteBag,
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
    claim_v3_quest, settle_weekly_tower_ranking, QuestClaimReceipt, TowerRankingEntry,
    TowerSettlementMail,
};
use xlqy3_shared::v3::dynamic_rates::{build_sky_board_snapshot, SkyBoardSnapshot};
use xlqy3_shared::v3::economy_cycle::{
    cap_kind_for_rare_consumable, execute_alchemy_craft, execute_filter_purify_with_money,
    execute_material_repair_tier, DailyCoreCapKind, DailyCoreCapTracker,
};
use xlqy3_shared::v3::equipment::{
    apply_temp_enchant, upgrade_equipment_tier, RecycleSummary, TempEnchantReceipt,
    TierUpgradeReceipt, V3EquipmentItem,
};
use xlqy3_shared::v3::pets_gacha::{
    active_mythic_passive, apply_pet_bound_spring, pull_beast_token, GachaPullOutcome,
    GachaRewardTier,
};
use xlqy3_shared::v3::titles::{
    compute_effective_titles, equip_title, prune_expired_titles, unlock_title, PlayerTitleState,
    TitleUnlockOutcome,
};
use xlqy3_shared::v3::world_boss::{
    effective_boss_respawn_ms, format_boss_spawn_announcement, roll_fixed_boss_loot,
    roll_rare_world_boss_loot, BossDamageLedger, FixedBossLoot, RareWorldBossLoot,
};

use crate::v3_config;
use crate::v3_loot::{luck_tide_broadcast_message, resolve_monster_kill_loot, MonsterKillLootOutcome};
use crate::v3_store::{V3PlayerRecord, V3SqliteStore};

#[derive(Debug, Clone)]
pub struct LiveBossInstance {
    pub boss_id: String,
    pub name: String,
    pub map_name: String,
    pub coord: [i32; 2],
    pub is_rare: bool,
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
}

/// Authoritative XLQY 3.0 runtime service held by the server.
pub struct V3RuntimeService {
    pub store: V3SqliteStore,
    pub last_tide_window: Option<u64>,
    pub next_rare_wave_ms: Option<u64>,
    pub bosses: BTreeMap<String, LiveBossInstance>,
    pub next_equip_uid: u64,
    pub players: BTreeMap<String, V3PlayerRecord>,
    pub last_gacha_rewards: BTreeMap<String, String>,
    pub gacha_pull_seqs: BTreeMap<String, u64>,
    pub last_gacha_batches: BTreeMap<String, Vec<V3GachaOutcomeWire>>,
    pub tower_week_cache: BTreeMap<String, Vec<TowerRankingEntry>>,
}

impl V3RuntimeService {
    pub fn new(store: V3SqliteStore) -> Self {
        Self {
            store,
            last_tide_window: None,
            next_rare_wave_ms: None,
            bosses: BTreeMap::new(),
            next_equip_uid: 10_000,
            players: BTreeMap::new(),
            last_gacha_rewards: BTreeMap::new(),
            gacha_pull_seqs: BTreeMap::new(),
            last_gacha_batches: BTreeMap::new(),
            tower_week_cache: BTreeMap::new(),
        }
    }

    /// Rekey all in-memory and WAL-persisted XLQY 3.0 state when a character renames.
    pub fn rekey_player(&mut self, old_name: &str, new_name: &str) {
        if old_name.is_empty() || new_name.is_empty() || old_name == new_name {
            return;
        }
        if let Some(mut rec) = self.players.remove(old_name) {
            rec.player_name = new_name.to_string();
            self.players.insert(new_name.to_string(), rec);
        }
        if let Some(val) = self.last_gacha_rewards.remove(old_name) {
            self.last_gacha_rewards.insert(new_name.to_string(), val);
        }
        if let Some(val) = self.gacha_pull_seqs.remove(old_name) {
            self.gacha_pull_seqs.insert(new_name.to_string(), val);
        }
        if let Some(val) = self.last_gacha_batches.remove(old_name) {
            self.last_gacha_batches.insert(new_name.to_string(), val);
        }
        for rows in self.tower_week_cache.values_mut() {
            for row in rows.iter_mut() {
                if row.player_name == old_name {
                    row.player_name = new_name.to_string();
                }
            }
        }
        if let Err(err) = self.store.rename_player(old_name, new_name) {
            tracing::error!(old_name, new_name, error = %err, "v3_store rename_player failed");
        }
    }

    fn sort_tower_entries(entries: &mut [TowerRankingEntry]) {
        entries.sort_by(|a, b| {
            b.highest_floor
                .cmp(&a.highest_floor)
                .then_with(|| a.clear_time_ms.cmp(&b.clear_time_ms))
                .then_with(|| a.player_name.cmp(&b.player_name))
        });
    }

    /// Return the sorted weekly 通天塔 leaderboard from memory, hydrating once
    /// from SQLite on cold miss so `build_wire_state()` performs zero disk I/O
    /// under the `World` lock.
    fn cached_tower_week(&mut self, week_key: &str) -> Vec<TowerRankingEntry> {
        if let Some(cached) = self.tower_week_cache.get(week_key) {
            return cached.clone();
        }
        let mut loaded = self.store.load_tower_week(week_key).unwrap_or_default();
        Self::sort_tower_entries(&mut loaded);
        self.tower_week_cache
            .insert(week_key.to_string(), loaded.clone());
        loaded
    }

    /// Update the in-memory weekly 通天塔 cache and enqueue an async WAL write.
    pub fn record_tower_entry_cached(&mut self, week_key: &str, entry: TowerRankingEntry) {
        if !self.tower_week_cache.contains_key(week_key) {
            let mut loaded = self.store.load_tower_week(week_key).unwrap_or_default();
            Self::sort_tower_entries(&mut loaded);
            self.tower_week_cache.insert(week_key.to_string(), loaded);
        }
        if let Some(rows) = self.tower_week_cache.get_mut(week_key) {
            if let Some(existing) = rows.iter_mut().find(|r| r.player_name == entry.player_name) {
                if entry.highest_floor > existing.highest_floor
                    || (entry.highest_floor == existing.highest_floor
                        && entry.clear_time_ms < existing.clear_time_ms)
                {
                    existing.highest_floor = entry.highest_floor;
                    existing.clear_time_ms = entry.clear_time_ms;
                    existing.profession = entry.profession.clone();
                }
            } else {
                rows.push(entry.clone());
            }
            Self::sort_tower_entries(rows);
        }
        if let Err(err) = self.store.record_tower_entry(week_key, &entry) {
            tracing::error!(week_key, player = %entry.player_name, error = %err, "v3_store record_tower_entry failed");
        }
    }

    /// Load or initialize the authoritative 3.0 player record and keep `money`
    /// synchronized with `player.gold`.
    pub fn ensure_player_record(&mut self, player: &PlayerState) -> &mut V3PlayerRecord {
        let name = player.name.clone();
        let gold = player.gold;
        let rec = self.players.entry(name.clone()).or_insert_with(|| {
            self.store
                .load_player(&name)
                .ok()
                .flatten()
                .unwrap_or_else(|| V3PlayerRecord {
                    player_name: name.clone(),
                    money: gold,
                    bag: V3InfiniteBag::default(),
                    filter_rule: xlqy3_shared::v3::equipment::EquipFilterRule::default(),
                    soft_pity: xlqy3_shared::v3::dynamic_rates::SoftPityState::default(),
                    gacha_pity: xlqy3_shared::v3::pets_gacha::GachaPityState::default(),
                    titles: PlayerTitleState::default(),
                    daily_caps: DailyCoreCapTracker::default(),
                })
        });
        rec.money = gold;
        rec
    }

    fn ensure_record_by_name(&mut self, player_name: &str) -> &mut V3PlayerRecord {
        self.players
            .entry(player_name.to_string())
            .or_insert_with(|| {
                self.store
                    .load_player(player_name)
                    .ok()
                    .flatten()
                    .unwrap_or_else(|| V3PlayerRecord {
                        player_name: player_name.to_string(),
                        money: 0,
                        bag: V3InfiniteBag::default(),
                        filter_rule: xlqy3_shared::v3::equipment::EquipFilterRule::default(),
                        soft_pity: xlqy3_shared::v3::dynamic_rates::SoftPityState::default(),
                        gacha_pity: xlqy3_shared::v3::pets_gacha::GachaPityState::default(),
                        titles: PlayerTitleState::default(),
                        daily_caps: DailyCoreCapTracker::default(),
                    })
            })
    }

    /// Reconcile derived character milestones, prune expired 7-day competitive
    /// titles, recompute capped passive bonuses, and sync them onto `player`.
    pub fn sync_player_titles(
        &mut self,
        player: &mut PlayerState,
        now_ms: u64,
    ) -> Vec<TitleUnlockOutcome> {
        let cfg = v3_config::current();
        self.ensure_player_record(player);
        let name = player.name.clone();
        let mut unlocked = Vec::new();
        let mut dirty = false;

        if let Some(rec) = self.players.get_mut(&name) {
            let has_divine = rec
                .bag
                .equip_bag
                .iter()
                .any(|e| e.tier == EquipTier::Divine);
            let has_triple_gold = rec.bag.equip_bag.iter().any(|e| {
                e.tier == EquipTier::Divine
                    && e.affixes.iter().filter(|a| a.is_gold).count() >= 3
            });
            let reached_recycle = rec.titles.progress.recycled_equips_total >= 100;
            let reached_daily = rec.titles.progress.daily_quests_completed >= 10;
            let reached_enchant = rec.titles.progress.enchants_applied >= 10;
            let reached_stall = rec.titles.progress.stall_sales_total >= 100_000_000;
            let reached_six_mythics = rec.titles.progress.mythic_pets_seen.len() >= 6;

            let mut try_unlock = |id: &str| {
                if let Ok(out) = unlock_title(&mut rec.titles, &cfg.titles, id, now_ms) {
                    if out.newly_unlocked {
                        dirty = true;
                        unlocked.push(out);
                    }
                }
            };
            if (player.asc_class as u8) >= (AscClass::Third as u8) {
                try_unlock("ascension_3");
            }
            if (player.asc_class as u8) >= (AscClass::Fourth as u8) {
                try_unlock("ascension_4");
            }
            if player.married {
                try_unlock("eternal_bond");
            }
            if player.gold >= 1_000_000_000 {
                try_unlock("wealth_1b");
            }
            if player.death_immunity_expires_at_ms > 0 {
                try_unlock("immortal_pill_taster");
            }
            if has_divine {
                try_unlock("first_divine_drop");
            }
            if has_triple_gold {
                try_unlock("triple_gold_artisan");
            }
            if reached_recycle {
                try_unlock("recycle_100");
            }
            if reached_daily {
                try_unlock("daily_artisan_10");
            }
            if reached_enchant {
                try_unlock("enchant_master_10");
            }
            if reached_stall {
                try_unlock("stall_100m");
            }
            if reached_six_mythics {
                try_unlock("all_six_mythic_pets");
            }

            if !prune_expired_titles(&mut rec.titles, now_ms).is_empty() {
                dirty = true;
            }
            let summary = compute_effective_titles(&rec.titles, &cfg.titles, now_ms);
            player.active_title = summary.active_overhead_name;
            player.active_title_tier = summary.active_overhead_tier;
            player.title_bonuses = summary.total_bonus;
            if dirty {
                let _ = self.store.save_player(rec, now_ms);
            }
        }
        unlocked
    }

    /// Unlock a specific config-driven title for `player` (persists & refreshes
    /// `player.active_title` / `player.title_bonuses`).
    pub fn unlock_player_title(
        &mut self,
        player: &mut PlayerState,
        title_id: &str,
        now_ms: u64,
    ) -> Option<TitleUnlockOutcome> {
        let cfg = v3_config::current();
        self.ensure_player_record(player);
        let name = player.name.clone();
        let outcome = {
            let rec = self.players.get_mut(&name)?;
            let out = unlock_title(&mut rec.titles, &cfg.titles, title_id, now_ms).ok()?;
            let summary = compute_effective_titles(&rec.titles, &cfg.titles, now_ms);
            player.active_title = summary.active_overhead_name;
            player.active_title_tier = summary.active_overhead_tier;
            player.title_bonuses = summary.total_bonus;
            if out.newly_unlocked || out.refreshed_timed {
                let _ = self.store.save_player(rec, now_ms);
            }
            out
        };
        (outcome.newly_unlocked || outcome.refreshed_timed).then_some(outcome)
    }

    /// Record completed 0%-tax stall sales volume for the seller and unlock
    /// economic titles (`stall_100m` / `wealth_1b`) when thresholds are reached.
    pub fn record_stall_sale(
        &mut self,
        seller: &mut PlayerState,
        sale_amount: u64,
        now_ms: u64,
    ) -> Vec<TitleUnlockOutcome> {
        self.ensure_player_record(seller);
        if let Some(rec) = self.players.get_mut(&seller.name) {
            rec.titles.progress.stall_sales_total = rec
                .titles
                .progress
                .stall_sales_total
                .saturating_add(sale_amount);
            rec.money = seller.gold;
            let _ = self.store.save_player(rec, now_ms);
        }
        self.sync_player_titles(seller, now_ms)
    }

    pub fn current_week_key(now_ms: u64) -> String {
        let week_idx = now_ms / (7 * 86_400 * 1_000);
        format!("week-{week_idx}")
    }

    /// Resolve a config map or dungeon alias to its concrete loaded map key and
    /// verified passable interior pixel entrance coordinates.
    pub fn resolve_map_destination(
        cfg: &xlqy3_shared::v3::config::V3ConfigBundle,
        map_name: &str,
    ) -> (String, u16, u16) {
        match map_name {
            "灵兽谷" => ("天乾".into(), 1878, 892),
            "御风台" => ("地兑".into(), 1878, 892),
            "通天塔" => ("小比武场".into(), 1248, 1008),
            other => {
                if let Some(m) = cfg.map_policy.maps.iter().find(|e| e.map_name == other) {
                    (
                        other.into(),
                        u16::try_from(m.entrance[0].max(0)).unwrap_or(1776),
                        u16::try_from(m.entrance[1].max(0)).unwrap_or(770),
                    )
                } else {
                    (other.into(), 1776, 770)
                }
            }
        }
    }

    /// Build the authoritative binary `S2cV3State` payload for `player`.
    pub fn build_wire_state(
        &mut self,
        player: &PlayerState,
        now_ms: u64,
        ok: bool,
        message: String,
    ) -> V3StateWire {
        let cfg = v3_config::current();
        let board = build_sky_board_snapshot(now_ms, &cfg.dynamic_rates);
        let rec = self.ensure_player_record(player).clone();
        let week_key = Self::current_week_key(now_ms);
        let ranks = self.cached_tower_week(&week_key);
        let tower_ranks: Vec<V3TowerRankRowWire> = ranks
            .into_iter()
            .enumerate()
            .take(50)
            .map(|(i, e)| {
                let rank = (i + 1) as u32;
                let reward_preview = cfg
                    .dungeons_dailies
                    .sky_tower
                    .weekly_ranking
                    .tiers
                    .iter()
                    .find(|t| rank >= t.min_rank && rank <= t.max_rank)
                    .map(|t| {
                        let mut parts = Vec::new();
                        if t.beast_tokens > 0 {
                            parts.push(format!("天兽令×{}", t.beast_tokens));
                        }
                        if t.divine_shards > 0 {
                            parts.push(format!("神器碎片×{}", t.divine_shards));
                        }
                        if t.enhance_gems > 0 {
                            parts.push(format!("强化宝石×{}", t.enhance_gems));
                        }
                        if t.money > 0 {
                            parts.push(format!(
                                "{}钱",
                                xlqy3_shared::v3::currency::format_money_zh(t.money)
                            ));
                        }
                        parts.join(" + ")
                    })
                    .unwrap_or_else(|| "每周日 24:00 邮件发奖".into());
                V3TowerRankRowWire {
                    rank,
                    player_name: e.player_name,
                    profession: e.profession,
                    highest_floor: e.highest_floor,
                    clear_time_secs: (e.clear_time_ms / 1_000) as u32,
                    weekly_reward_preview: reward_preview,
                }
            })
            .collect();

        let token_name = &cfg.pets_gacha.gacha.token_item_name;
        let bag_tokens: u64 = player
            .inventory
            .bag
            .iter()
            .flatten()
            .filter(|i| i.name == *token_name)
            .map(|i| u64::from(i.quantity))
            .sum();
        let v3_tokens: u64 = rec.bag.count_item(token_name);
        let token_count = bag_tokens.saturating_add(v3_tokens);

        let equips: Vec<V3EquipItemWire> = rec
            .bag
            .equip_bag
            .iter()
            .map(|e| {
                let (enc_label, enc_rem) = e
                    .temp_enchant
                    .as_ref()
                    .filter(|te| te.expires_at_ms > now_ms)
                    .map(|te| {
                        (
                            format!("24h {} +{}{}", te.label, te.value, te.unit),
                            (te.expires_at_ms - now_ms) / 1_000,
                        )
                    })
                    .unwrap_or_default();
                V3EquipItemWire {
                    item_uid: e.item_uid,
                    name: e.name.clone(),
                    slot_kind: e.slot_kind,
                    tier: e.tier as u8,
                    affixes: e
                        .affixes
                        .iter()
                        .map(|a| V3AffixWire {
                            stat_id: a.id.clone(),
                            label: format!("{} +{}{}", a.label, a.value, a.unit),
                            value: a.value,
                            gold: a.is_gold,
                        })
                        .collect(),
                    enchant_label: enc_label,
                    enchant_remaining_secs: enc_rem,
                    level: e.level,
                    enhance_stars: e.enhance_stars,
                }
            })
            .collect();

        let mut items: Vec<V3StackItemWire> = rec
            .bag
            .item_bag
            .iter()
            .map(|it| V3StackItemWire {
                item_uid: it.item_uid,
                name: it.name.clone(),
                category: it.category.wire_code(),
                quantity: it.quantity,
                pet_spring_remaining_secs: it
                    .pet_spring_expires_ms
                    .saturating_sub(now_ms)
                    / 1_000,
            })
            .collect();
        // Also surface live stack items from `player.inventory.bag` so players see all real items.
        for (slot_idx, slot) in player.inventory.bag.iter().enumerate() {
            if let Some(it) = slot {
                if !items.iter().any(|x| x.name == it.name) {
                    let cat = xlqy3_shared::v3::bag::categorize_item(&it.name, it.kind).wire_code();
                    items.push(V3StackItemWire {
                        item_uid: 900_000 + slot_idx as u64,
                        name: it.name.clone(),
                        category: cat,
                        quantity: u64::from(it.quantity),
                        pet_spring_remaining_secs: 0,
                    });
                }
            }
        }

        let tide_maps = board
            .luck_tide
            .active_maps
            .iter()
            .map(|m| {
                let (_, ex, ey) = Self::resolve_map_destination(&cfg, m);
                V3TideMapWire {
                    map_name: m.clone(),
                    x: ex,
                    y: ey,
                }
            })
            .collect();

        let realm_options = cfg
            .economy
            .secret_realm_scroll
            .destinations
            .iter()
            .map(|d| V3RealmOptionWire {
                id: d.id.clone(),
                label: d.label.clone(),
                map_name: d.map_name.clone(),
                entry_fee: d.entry_fee,
            })
            .collect();

        let last_gacha_reward = self
            .last_gacha_rewards
            .get(&player.name)
            .cloned()
            .unwrap_or_default();
        let gacha_pull_seq = self
            .gacha_pull_seqs
            .get(&player.name)
            .copied()
            .unwrap_or(0);
        let gacha_batch_results = self
            .last_gacha_batches
            .get(&player.name)
            .cloned()
            .unwrap_or_default();

        let mut titles_state = rec.titles.clone();
        prune_expired_titles(&mut titles_state, now_ms);
        let title_summary = compute_effective_titles(&titles_state, &cfg.titles, now_ms);
        let equipped_id = title_summary.active_overhead_id.clone();
        let titles: Vec<V3TitleEntryWire> = cfg
            .titles
            .titles
            .iter()
            .map(|def| {
                let owned_rec = titles_state.owned.iter().find(|o| o.id == def.id);
                let expires_remaining_secs = owned_rec
                    .map(|o| o.remaining_secs(now_ms))
                    .unwrap_or(0);
                V3TitleEntryWire {
                    id: def.id.clone(),
                    name: def.name.clone(),
                    category: def.category.wire_code(),
                    tier: def.tier_wire_code(),
                    description: def.description.clone(),
                    condition_text: def.condition_text.clone(),
                    bonus_summary: def.bonus.format_zh(),
                    owned: owned_rec.is_some(),
                    equipped: owned_rec.is_some() && equipped_id == def.id,
                    timed: def.is_timed(),
                    expires_remaining_secs,
                }
            })
            .collect();
        let title_milestones: Vec<V3TitleMilestoneWire> = cfg
            .titles
            .milestones
            .iter()
            .map(|m| V3TitleMilestoneWire {
                required_count: m.required_count,
                label: m.label.clone(),
                bonus_summary: m.bonus.format_zh(),
                reached: title_summary.owned_count >= m.required_count,
            })
            .collect();

        let daily_caps: Vec<V3DailyCapWire> = rec
            .daily_caps
            .status_rows(now_ms, &cfg.economy_cycle.daily_core_caps)
            .into_iter()
            .map(|r| V3DailyCapWire {
                key: r.key,
                label: r.label,
                used: r.used,
                limit: r.limit,
            })
            .collect();

        let cp = compute_player_combat_power(player, None, Some(&rec), now_ms);
        let map_recs: Vec<V3MapRecWire> = build_map_recommendations(cp.total_cp, &cfg.map_policy)
            .into_iter()
            .map(|r| V3MapRecWire {
                map_name: r.map_name,
                track_code: match r.track {
                    MapTrack::City => 0,
                    MapTrack::EastChina => 1,
                    MapTrack::CentralChina => 2,
                    MapTrack::SecretRealm => 3,
                },
                difficulty_tier: r.difficulty_tier,
                tier_label: r.tier_label,
                recommended_cp_min: r.recommended_cp_min,
                recommended_cp_optimal: r.recommended_cp_optimal,
                status_code: r.status as u8,
                equip_drop_mult_x100: (r.equip_drop_mult * 100.0).round() as u32,
                gold_affix_mult_x100: (r.gold_affix_mult * 100.0).round() as u32,
                rare_drop_mult_x100: (r.rare_drop_mult * 100.0).round() as u32,
                material_tier_label: r.material_tier_label,
                land_scroll_selectable: r.land_scroll_selectable,
                entrance_x: r.entrance[0].clamp(0, i32::from(u16::MAX)) as u16,
                entrance_y: r.entrance[1].clamp(0, i32::from(u16::MAX)) as u16,
            })
            .collect();
        let combat_power = Some(V3CombatPowerWire {
            total_cp: cp.total_cp,
            offense_score: cp.offense_score,
            survival_score: cp.survival_score,
            gear_score: cp.gear_score,
            pet_score: cp.pet_score,
            mount_title_score: cp.mount_title_score,
            realm_label: cp.realm_label,
            advice: cp.advice,
        });

        V3StateWire {
            ok,
            message,
            period_label: board.period.label,
            equip_drop_mult: board.period.equip_drop_mult,
            gold_affix_mult: board.period.gold_affix_mult,
            rare_drop_mult: board.period.rare_drop_mult,
            tide_maps,
            next_rotation_secs: board.luck_tide.next_rotation_ms.saturating_sub(now_ms) / 1_000,
            realm_options,
            token_count,
            mythic_pity: rec.gacha_pity.mythic_pity,
            mythic_hard_pity: cfg.pets_gacha.gacha.mythic_hard_pity,
            rare_pity: rec.gacha_pity.rare_pity,
            rare_hard_pity: cfg.pets_gacha.gacha.rare_hard_pity,
            last_gacha_reward,
            equips,
            items,
            filter_min_tier: rec.filter_rule.always_keep_min_tier as u8,
            filter_min_affixes: rec.filter_rule.min_affix_count as u8,
            filter_min_gold_affixes: rec.filter_rule.min_gold_affixes as u8,
            tower_ranks,
            titles,
            title_milestones,
            equipped_title_id: equipped_id,
            equipped_title_name: title_summary.active_overhead_name,
            equipped_title_tier: title_summary.active_overhead_tier,
            title_owned_count: title_summary.owned_count,
            title_total_bonus_summary: title_summary.total_bonus.format_zh(),
            gacha_pull_seq,
            gacha_batch_results,
            daily_caps,
            combat_power,
            map_recommendations: map_recs,
            open_sheet: 0,
            filter: V3EquipFilterWire {
                auto_recycle: rec.filter_rule.auto_recycle_enabled,
                match_mode: rec.filter_rule.match_mode,
                tier_mask: rec.filter_rule.tier_mask,
                slot_mask: rec.filter_rule.slot_mask,
                min_level: rec.filter_rule.min_level,
                affix_mask: rec.filter_rule.effective_affix_mask(),
                affix_match_all: rec.filter_rule.affix_match_all,
                affix_require_gold: rec.filter_rule.affix_require_gold,
                protect_enchanted: rec.filter_rule.protect_enchanted,
                protect_enhanced: rec.filter_rule.protect_enhanced,
            },
        }
    }

    /// Execute an authoritative `C2sV3Action` against live `player` and `world.v3`.
    /// Returns `(S2cV3State payload, optional teleport destination (map_name, x, y))`.
    #[allow(clippy::too_many_arguments)]
    pub fn handle_session_action<R: Rng + ?Sized>(
        &mut self,
        player: &mut PlayerState,
        now_ms: u64,
        action: V3ActionKind,
        param_str: &str,
        param_u64: u64,
        min_tier: u8,
        min_affixes: u8,
        min_gold_affixes: u8,
        rng: &mut R,
    ) -> (V3StateWire, Option<(String, u16, u16)>) {
        self.handle_session_action_with_filter(
            player,
            now_ms,
            action,
            param_str,
            param_u64,
            min_tier,
            min_affixes,
            min_gold_affixes,
            V3EquipFilterWire::default(),
            rng,
        )
    }

    /// Execute an authoritative `C2sV3Action` with the full composable equipment filter payload.
    #[allow(clippy::too_many_arguments)]
    pub fn handle_session_action_with_filter<R: Rng + ?Sized>(
        &mut self,
        player: &mut PlayerState,
        now_ms: u64,
        action: V3ActionKind,
        param_str: &str,
        param_u64: u64,
        min_tier: u8,
        min_affixes: u8,
        min_gold_affixes: u8,
        filter: V3EquipFilterWire,
        rng: &mut R,
    ) -> (V3StateWire, Option<(String, u16, u16)>) {
        let cfg = v3_config::current();
        self.ensure_player_record(player);
        let name = player.name.clone();
        let mut teleport = None;
        let mut ok = true;
        let mut message = String::new();

        match action {
            V3ActionKind::Status => {}
            V3ActionKind::SecretRealmTravel => {
                if player.dead || player.life <= 0 {
                    ok = false;
                    message = xlqy3_shared::tr!("死亡状态下无法使用秘境卷轴传送").into();
                } else if player.on_sale {
                    ok = false;
                    message = xlqy3_shared::tr!("摆摊状态下无法使用秘境卷轴传送，请先收摊").into();
                } else if let Some(dest) = cfg
                    .economy
                    .secret_realm_scroll
                    .destinations
                    .iter()
                    .find(|d| d.id == param_str || d.map_name == param_str)
                {
                    let gold = player.gold;
                    if gold < dest.entry_fee {
                        ok = false;
                        message = format!(
                            "钱不足，进入「{}」需要 {} 钱",
                            dest.label,
                            xlqy3_shared::v3::currency::format_money_zh(dest.entry_fee)
                        );
                    } else {
                        player.gold = gold - dest.entry_fee;
                        if let Some(rec) = self.players.get_mut(&name) {
                            rec.money = player.gold;
                            let _ = self.store.save_player(rec, now_ms);
                        }
                        let (real_map, dest_x, dest_y) =
                            Self::resolve_map_destination(&cfg, &dest.map_name);
                        teleport = Some((real_map, dest_x, dest_y));
                        message = format!(
                            "消耗 {} 钱，传送至「{}」",
                            xlqy3_shared::v3::currency::format_money_zh(dest.entry_fee),
                            dest.label
                        );
                    }
                } else {
                    ok = false;
                    message = format!("未知秘境目的地：{param_str}");
                }
            }
            V3ActionKind::GachaPull | V3ActionKind::GachaPull10 => {
                let pulls: u64 = if action == V3ActionKind::GachaPull10 { 10 } else { 1 };
                let token_name = cfg.pets_gacha.gacha.token_item_name.clone();
                let v3_count = self
                    .players
                    .get(&name)
                    .map(|rec| rec.bag.count_item(&token_name))
                    .unwrap_or(0);
                let legacy_count: u64 = player
                    .inventory
                    .bag
                    .iter()
                    .filter_map(|s| s.as_ref())
                    .filter(|it| it.name == token_name)
                    .map(|it| u64::from(it.quantity))
                    .sum();
                let total_available = v3_count.saturating_add(legacy_count);
                if total_available < pulls {
                    ok = false;
                    message = if pulls == 1 {
                        format!("缺少「{token_name}」，无法摇奖")
                    } else {
                        xlqy3_shared::tr!(
                            fmt "「{token_name}」不足：十连需要 {pulls} 枚，当前拥有 {total_available} 枚"
                        )
                    };
                } else if let Some(rec) = self.players.get_mut(&name) {
                    // Atomically deduct `pulls` tokens from V3 bag first, then legacy bag.
                    let from_v3 = v3_count.min(pulls);
                    if from_v3 > 0 {
                        let _ = rec.bag.consume_item(&token_name, from_v3);
                    }
                    let mut rem = pulls - from_v3;
                    if rem > 0 {
                        for slot in &mut player.inventory.bag {
                            if rem == 0 {
                                break;
                            }
                            if let Some(it) = slot {
                                if it.name == token_name && it.quantity > 0 {
                                    let take = u64::from(it.quantity).min(rem);
                                    it.quantity -= take as u16;
                                    rem -= take;
                                    if it.quantity == 0 {
                                        *slot = None;
                                    }
                                }
                            }
                        }
                    }

                    let mut batch_wire = Vec::with_capacity(pulls as usize);
                    let mut mythic_hits = 0u32;
                    let mut rare_hits = 0u32;
                    let mut growth_hits = 0u32;
                    let mut highlight_names = Vec::new();
                    let max_bal = cfg.economy.currency.max_balance;

                    for _ in 0..pulls {
                        let out =
                            pull_beast_token(&name, &mut rec.gacha_pity, &cfg.pets_gacha, rng);
                        let tier_u8 = match out.tier {
                            GachaRewardTier::Growth => {
                                growth_hits += 1;
                                0
                            }
                            GachaRewardTier::Rare => {
                                rare_hits += 1;
                                highlight_names.push(out.item_name.clone());
                                1
                            }
                            GachaRewardTier::Mythic => {
                                mythic_hits += 1;
                                highlight_names.push(format!("★{}", out.item_name));
                                2
                            }
                        };

                        if out.item_name == "钱袋(5万)" {
                            let gain = 50_000u64.saturating_mul(u64::from(out.count));
                            let _ = credit_money(&mut player.gold, gain, max_bal);
                            rec.money = player.gold;
                        } else {
                            let item_kind: u8 = match out.tier {
                                GachaRewardTier::Mythic | GachaRewardTier::Rare => 8,
                                GachaRewardTier::Growth => 11,
                            };
                            rec.bag.add_item(
                                out.item_name.clone(),
                                item_kind,
                                u64::from(out.count),
                                false,
                                0,
                                0,
                                vec![],
                            );
                        }

                        match out.tier {
                            GachaRewardTier::Rare => {
                                let _ = unlock_title(
                                    &mut rec.titles,
                                    &cfg.titles,
                                    "first_rare_pet",
                                    now_ms,
                                );
                            }
                            GachaRewardTier::Mythic => {
                                let _ = unlock_title(
                                    &mut rec.titles,
                                    &cfg.titles,
                                    "first_mythic_pet",
                                    now_ms,
                                );
                                if !rec.titles.progress.mythic_pets_seen.contains(&out.item_name) {
                                    rec.titles.progress.mythic_pets_seen.push(out.item_name.clone());
                                }
                                if rec.titles.progress.mythic_pets_seen.len() >= 6 {
                                    let _ = unlock_title(
                                        &mut rec.titles,
                                        &cfg.titles,
                                        "all_six_mythic_pets",
                                        now_ms,
                                    );
                                }
                            }
                            GachaRewardTier::Growth => {}
                        }

                        batch_wire.push(V3GachaOutcomeWire {
                            tier: tier_u8,
                            item_name: out.item_name,
                            count: out.count,
                            triggered_hard_pity: out.triggered_hard_pity,
                            mythic_pity_after: out.mythic_pity_after,
                            rare_pity_after: out.rare_pity_after,
                        });
                    }

                    let _ = self.store.save_player(rec, now_ms);
                    let seq = self.gacha_pull_seqs.entry(name.clone()).or_insert(0);
                    *seq = seq.saturating_add(1);

                    let reward_desc = if pulls == 1 {
                        let first = &batch_wire[0];
                        format!("{} ×{}", first.item_name, first.count)
                    } else if !highlight_names.is_empty() {
                        xlqy3_shared::tr!(
                            "十连：{}（神兽×{} · 珍稀×{} · 补给×{}）",
                            highlight_names.join("、"),
                            mythic_hits,
                            rare_hits,
                            growth_hits
                        )
                    } else {
                        xlqy3_shared::tr!(fmt "十连：成长补给 ×{growth_hits}")
                    };
                    self.last_gacha_rewards
                        .insert(name.clone(), reward_desc.clone());
                    self.last_gacha_batches.insert(name.clone(), batch_wire);
                    message = if pulls == 1 {
                        format!("天兽令摇奖获得：{reward_desc}")
                    } else {
                        xlqy3_shared::tr!(fmt "天兽令十连召灵：{reward_desc}")
                    };
                }
            }
            V3ActionKind::UpdateEquipFilter => {
                if let Some(rec) = self.players.get_mut(&name) {
                    rec.filter_rule.always_keep_min_tier = EquipTier::from_item_class(min_tier);
                    rec.filter_rule.min_affix_count = usize::from(min_affixes);
                    rec.filter_rule.min_gold_affixes = usize::from(min_gold_affixes);
                    if filter.tier_mask != 0
                        || filter.auto_recycle
                        || filter.match_mode != 0
                        || filter.slot_mask != 0
                        || filter.min_level != 0
                        || filter.affix_mask != 0
                        || filter.affix_match_all
                        || filter.affix_require_gold
                        || !filter.protect_enchanted
                        || !filter.protect_enhanced
                    {
                        rec.filter_rule.auto_recycle_enabled = filter.auto_recycle;
                        rec.filter_rule.match_mode = filter.match_mode.min(1);
                        rec.filter_rule.tier_mask = filter.tier_mask;
                        rec.filter_rule.slot_mask = filter.slot_mask;
                        rec.filter_rule.min_level = filter.min_level;
                        rec.filter_rule.affix_mask = filter.affix_mask;
                        rec.filter_rule.affix_match_all = filter.affix_match_all;
                        rec.filter_rule.affix_require_gold = filter.affix_require_gold;
                        rec.filter_rule.protect_enchanted = filter.protect_enchanted;
                        rec.filter_rule.protect_enhanced = filter.protect_enhanced;
                        rec.filter_rule.keep_if_any_affix_ids.clear();
                    } else {
                        rec.filter_rule.tier_mask =
                            xlqy3_shared::v3::equipment::TIER_MASK_EXPLICIT
                                | xlqy3_shared::v3::equipment::EquipFilterRule::tier_mask_from_min(
                                    rec.filter_rule.always_keep_min_tier,
                                );
                    }
                    let _ = self.store.save_player(rec, now_ms);
                    message = xlqy3_shared::tr!("已保存滤装规则").into();
                }
            }
            V3ActionKind::OneClickRecycle => {
                if let Some(mut rec) = self.players.remove(&name) {
                    rec.money = player.gold;
                    let active_pet_name = player.inventory.equip[9].as_ref().map(|p| p.name.as_str());
                    if param_u64 > 0 {
                        match self.recycle_single_equip_at(
                            &mut rec,
                            param_u64,
                            active_pet_name,
                            now_ms,
                            rng,
                        ) {
                            Ok((eq, summary)) => {
                                player.gold = rec.money;
                                player.numen =
                                    player.numen.saturating_add(summary.numen_gained as i32);
                                rec.titles.progress.recycled_equips_total = rec
                                    .titles
                                    .progress
                                    .recycled_equips_total
                                    .saturating_add(summary.recycled_count as u64);
                                if rec.titles.progress.recycled_equips_total >= 100 {
                                    let _ = unlock_title(
                                        &mut rec.titles,
                                        &cfg.titles,
                                        "recycle_100",
                                        now_ms,
                                    );
                                }
                                let _ = self.store.save_player(&rec, now_ms);
                                let tier_zh = match eq.tier {
                                    EquipTier::Mortal => xlqy3_shared::tr!("凡器"),
                                    EquipTier::Spirit => xlqy3_shared::tr!("法器"),
                                    EquipTier::Treasure => xlqy3_shared::tr!("宝器"),
                                    EquipTier::Immortal => xlqy3_shared::tr!("仙器"),
                                    EquipTier::Divine => xlqy3_shared::tr!("神器"),
                                };
                                let mut extra = String::new();
                                if summary.divine_shards > 0 {
                                    extra.push_str(&xlqy3_shared::tr!(
                                        "、神器碎片×{}",
                                        summary.divine_shards
                                    ));
                                }
                                if summary.enhance_gem_shards > 0 {
                                    extra.push_str(&xlqy3_shared::tr!(
                                        "、强化宝石碎片×{}",
                                        summary.enhance_gem_shards
                                    ));
                                }
                                message = xlqy3_shared::tr!(
                                    "单件回收【{}·{}】：获得 {} 钱、{} 元神{}",
                                    tier_zh,
                                    eq.name,
                                    xlqy3_shared::v3::currency::format_money_zh(
                                        summary.money_gained
                                    ),
                                    summary.numen_gained,
                                    extra
                                );
                            }
                            Err(e) => {
                                ok = false;
                                message = e;
                            }
                        }
                        self.players.insert(name.clone(), rec);
                    } else {
                        let summary =
                            self.one_click_recycle_at(&mut rec, active_pet_name, now_ms, rng);
                        player.gold = rec.money;
                        player.numen = player.numen.saturating_add(summary.numen_gained as i32);
                        rec.titles.progress.recycled_equips_total = rec
                            .titles
                            .progress
                            .recycled_equips_total
                            .saturating_add(summary.recycled_count as u64);
                        if rec.titles.progress.recycled_equips_total >= 100 {
                            let _ = unlock_title(
                                &mut rec.titles,
                                &cfg.titles,
                                "recycle_100",
                                now_ms,
                            );
                        }
                        let _ = self.store.save_player(&rec, now_ms);
                        self.players.insert(name.clone(), rec);
                        let mut extra = String::new();
                        if summary.divine_shards > 0 {
                            extra.push_str(&xlqy3_shared::tr!("、神器碎片×{}", summary.divine_shards));
                        }
                        if summary.enhance_gem_shards > 0 {
                            extra.push_str(&xlqy3_shared::tr!(
                                "、强化宝石碎片×{}",
                                summary.enhance_gem_shards
                            ));
                        }
                        message = xlqy3_shared::tr!(
                            "一键回收 {} 件装备，获得 {} 钱、{} 元神{}",
                            summary.recycled_count,
                            xlqy3_shared::v3::currency::format_money_zh(summary.money_gained),
                            summary.numen_gained,
                            extra
                        );
                    }
                }
            }
            V3ActionKind::TierUpgrade => {
                let mat_names: Vec<String> = cfg
                    .equipment_rules
                    .tier_upgrades
                    .iter()
                    .map(|r| r.material_name.clone())
                    .collect();
                if let Some(mut rec) = self.players.remove(&name) {
                    rec.money = player.gold;
                    for m in &mat_names {
                        Self::absorb_legacy_bag_item(player, &mut rec, m);
                    }
                    match self.upgrade_equip(&mut rec, param_u64) {
                        Ok(receipt) => {
                            player.gold = rec.money;
                            let _ = self.store.save_player(&rec, now_ms);
                            message = format!(
                                "升品成功：保留全部天生词条，花费 {} 钱",
                                xlqy3_shared::v3::currency::format_money_zh(receipt.money_spent)
                            );
                        }
                        Err(e) => {
                            ok = false;
                            message = e;
                        }
                    }
                    self.players.insert(name.clone(), rec);
                }
            }
            V3ActionKind::TempEnchant24h => {
                if let Some(mut rec) = self.players.remove(&name) {
                    rec.money = player.gold;
                    let enchant_id = if param_str.is_empty() {
                        cfg.equipment_rules
                            .temporary_enchant
                            .directions
                            .first()
                            .map(|r| r.id.as_str())
                            .unwrap_or("east_atk")
                    } else {
                        param_str
                    };
                    if let Some(dir) = cfg
                        .equipment_rules
                        .temporary_enchant
                        .directions
                        .iter()
                        .find(|d| d.id == enchant_id)
                    {
                        Self::absorb_legacy_bag_item(player, &mut rec, &dir.mob_material);
                        Self::absorb_legacy_bag_item(player, &mut rec, &dir.gather_material);
                    }
                    match self.enchant_equip(&mut rec, param_u64, enchant_id, now_ms) {
                        Ok(receipt) => {
                            player.gold = rec.money;
                            rec.titles.progress.enchants_applied =
                                rec.titles.progress.enchants_applied.saturating_add(1);
                            if rec.titles.progress.enchants_applied >= 10 {
                                let _ = unlock_title(
                                    &mut rec.titles,
                                    &cfg.titles,
                                    "enchant_master_10",
                                    now_ms,
                                );
                            }
                            let _ = self.store.save_player(&rec, now_ms);
                            message = format!(
                                "24h 限时附魔成功：{}（花费 {} 钱）",
                                receipt.direction_id,
                                xlqy3_shared::v3::currency::format_money_zh(receipt.money_spent)
                            );
                        }
                        Err(e) => {
                            ok = false;
                            message = e;
                        }
                    }
                    self.players.insert(name.clone(), rec);
                }
            }
            V3ActionKind::TowerChallenge => {
                // Live sessions route `TowerChallenge` to `session::instance::enter_tower`
                // so players must enter and clear real 通天塔 combat floors. Never grant
                // free gold, shards, or ranking progress directly from a client packet.
                ok = false;
                message = xlqy3_shared::tr!("请进入通天塔副本清怪通关，通关后自动结算本周排行与首通奖励").into();
            }
            V3ActionKind::EquipTitle => {
                if let Some(rec) = self.players.get_mut(&name) {
                    let requested = (!param_str.trim().is_empty()).then_some(param_str);
                    match equip_title(&mut rec.titles, &cfg.titles, requested, now_ms) {
                        Ok(Some(title_name)) => {
                            let summary =
                                compute_effective_titles(&rec.titles, &cfg.titles, now_ms);
                            player.active_title = summary.active_overhead_name;
                            player.active_title_tier = summary.active_overhead_tier;
                            player.title_bonuses = summary.total_bonus;
                            let _ = self.store.save_player(rec, now_ms);
                            message = xlqy3_shared::tr!(
                                "已佩戴称号【{}】（属性由称号图鉴收集自动生效，佩戴仅切换外观）",
                                title_name
                            );
                        }
                        Ok(None) => {
                            let summary =
                                compute_effective_titles(&rec.titles, &cfg.titles, now_ms);
                            player.active_title.clear();
                            player.active_title_tier = 0;
                            player.title_bonuses = summary.total_bonus;
                            let _ = self.store.save_player(rec, now_ms);
                            message = xlqy3_shared::tr!(
                                "已隐藏头顶称号（图鉴收集的被动属性加成依然生效）"
                            )
                            .to_string();
                        }
                        Err(e) => {
                            ok = false;
                            message = e;
                        }
                    }
                }
            }
            V3ActionKind::ListEquipToStall | V3ActionKind::ListStackToStall => {
                ok = false;
                message = xlqy3_shared::tr!("请通过实时摊位入口上架物品").into();
            }
            V3ActionKind::FilterPurify => {
                if let Some(rec) = self.players.get_mut(&name) {
                    rec.money = player.gold;
                    // Atomically move any matching catalysts/materials from native bag into V3 vault
                    // (conserves exact total count — zero duplication!).
                    if let Some(r) = cfg
                        .economy_cycle
                        .filter_purify
                        .recipes
                        .iter()
                        .find(|r| r.id == param_str)
                    {
                        Self::absorb_legacy_bag_item(player, rec, &r.input_item);
                        if r.catalyst_count > 0 {
                            Self::absorb_legacy_bag_item(
                                player,
                                rec,
                                &cfg.economy_cycle.filter_purify.catalyst_item,
                            );
                        }
                        if let Some(extra) = r.extra_combat_item.as_deref() {
                            Self::absorb_legacy_bag_item(player, rec, extra);
                        }
                    }
                    match execute_filter_purify_with_money(
                        &mut rec.bag,
                        &mut rec.money,
                        param_str,
                        param_u64,
                        &cfg.economy_cycle,
                        rng,
                    ) {
                        Ok(out) => {
                            player.gold = rec.money;
                            let _ = self.store.save_player(rec, now_ms);
                            let crit_note = if out.crit_procs > 0 {
                                xlqy3_shared::tr!("（触发 {} 次暴击双倍！）", out.crit_procs)
                            } else {
                                String::new()
                            };
                            if out.byproduct_gained > 0 && !out.byproduct_sand.is_empty() {
                                message = xlqy3_shared::tr!(
                                    "灵气滤鼎提纯 {} 次：获得「{}×{}」+ 副产「{}×{}」{}",
                                    out.batches_done,
                                    out.output_item,
                                    out.output_gained,
                                    out.byproduct_sand,
                                    out.byproduct_gained,
                                    crit_note
                                );
                            } else {
                                message = xlqy3_shared::tr!(
                                    "灵砂凝炼 {} 次：获得「{}×{}」（耗费 {} 钱）{}",
                                    out.batches_done,
                                    out.output_item,
                                    out.output_gained,
                                    xlqy3_shared::v3::currency::format_money_zh(out.money_spent),
                                    crit_note
                                );
                            }
                        }
                        Err(e) => {
                            ok = false;
                            message = e;
                        }
                    }
                }
            }
            V3ActionKind::AlchemyCraft => {
                if let Some(rec) = self.players.get_mut(&name) {
                    rec.money = player.gold;
                    if let Some(recipe) = cfg
                        .economy_cycle
                        .alchemy_recipes
                        .iter()
                        .find(|r| r.id == param_str)
                    {
                        for ing in &recipe.ingredients {
                            Self::absorb_legacy_bag_item(player, rec, &ing.item);
                        }
                    }
                    match execute_alchemy_craft(
                        &mut rec.bag,
                        &mut rec.money,
                        param_str,
                        param_u64.max(1),
                        &cfg.economy_cycle,
                    ) {
                        Ok(out) => {
                            player.gold = rec.money;
                            let _ = self.store.save_player(rec, now_ms);
                            let fee_note = if out.money_spent > 0 {
                                xlqy3_shared::tr!(
                                    "，催化费 {} 钱",
                                    xlqy3_shared::v3::currency::format_money_zh(out.money_spent)
                                )
                            } else {
                                String::new()
                            };
                            message = xlqy3_shared::tr!(
                                "丹器合成成功：获得「{}×{}」{}（可 0% 税自由摆摊）",
                                out.output_item,
                                out.output_gained,
                                fee_note
                            );
                        }
                        Err(e) => {
                            ok = false;
                            message = e;
                        }
                    }
                }
            }
            V3ActionKind::MaterialRepair => {
                if crate::v3_rules::is_money_repair_enabled() {
                    let tier_filter = param_str
                        .strip_prefix("tier:")
                        .and_then(|s| s.parse::<u8>().ok())
                        .map(EquipTier::from_item_class);
                    match self.money_repair_equipped_and_bag(player, tier_filter, now_ms) {
                        Ok(summary) => message = summary,
                        Err(e) => {
                            ok = false;
                            message = e;
                        }
                    }
                } else if let Some(tier_str) = param_str.strip_prefix("tier:") {
                    let tier_num = tier_str.parse::<u8>().unwrap_or(0);
                    let tier = EquipTier::from_item_class(tier_num);
                    if let Some(rec) = self.players.get_mut(&name) {
                        if let Some(rule) = cfg
                            .economy_cycle
                            .material_repair
                            .by_tier
                            .iter()
                            .find(|t| t.tier == tier)
                        {
                            Self::absorb_legacy_bag_item(player, rec, &rule.kit_item);
                            for raw in &rule.fallback_materials {
                                Self::absorb_legacy_bag_item(player, rec, &raw.item);
                            }
                        }
                        match execute_material_repair_tier(&mut rec.bag, tier, &cfg.economy_cycle) {
                            Ok(out) => {
                                // Also restore wear on the first matching damaged equipped/bag slot if any.
                                for slot in player
                                    .inventory
                                    .equip
                                    .iter_mut()
                                    .chain(player.inventory.bag.iter_mut())
                                {
                                    if let Some(it) = slot.as_mut() {
                                        if it.wear_max > 0
                                            && it.wear < it.wear_max
                                            && EquipTier::from_item_class(it.item_class.max(0) as u8)
                                                == tier
                                        {
                                            it.wear = it.wear_max;
                                            break;
                                        }
                                    }
                                }
                                let _ = self.store.save_player(rec, now_ms);
                                let used_desc = if let Some((k, c)) = out.used_kit {
                                    format!("{k}×{c}")
                                } else {
                                    out.used_raw
                                        .iter()
                                        .map(|(n, c)| format!("{n}×{c}"))
                                        .collect::<Vec<_>>()
                                        .join(" + ")
                                };
                                message = xlqy3_shared::tr!(
                                    fmt "材料精修完成（0 钱消耗）：消耗「{used_desc}」"
                                );
                            }
                            Err(e) => {
                                ok = false;
                                message = e;
                            }
                        }
                    }
                } else {
                    match self.material_repair_all_equipped_and_bag(player, now_ms) {
                        Ok(summary) => message = summary,
                        Err(e) => {
                            ok = false;
                            message = e;
                        }
                    }
                }
            }
            V3ActionKind::LandScrollTravel => {
                let target_map = param_str.trim();
                let policy = cfg.policy_for_map(target_map);
                let listed = cfg
                    .map_policy
                    .maps
                    .iter()
                    .any(|m| m.map_name == target_map && m.land_scroll_selectable);
                if player.dead || player.life <= 0 {
                    ok = false;
                    message = xlqy3_shared::tr!("死亡状态下无法使用土地卷轴传送").into();
                } else if player.on_sale {
                    ok = false;
                    message = xlqy3_shared::tr!("摆摊状态下无法使用土地卷轴传送，请先收摊").into();
                } else if !listed {
                    ok = false;
                    message = xlqy3_shared::tr!(
                        fmt "「{target_map}」无法直接传送，请从外层进入"
                    );
                } else {
                    let (_, ex, ey) = Self::resolve_map_destination(&cfg, target_map);
                    teleport = Some((target_map.to_string(), ex, ey));
                    let cp = compute_player_combat_power(
                        player,
                        None,
                        self.players.get(&name),
                        now_ms,
                    );
                    let status = assess_map_for_cp(cp.total_cp, &policy);
                    message = match status {
                        MapDifficultyStatus::Danger => xlqy3_shared::tr!(
                            "土地卷轴已送达「{}」门口 [{}, {}]！【战力警示】推荐战力 {}~{}，当前战力 {}（极度危险，受战力压制极易被秒，建议嗑丹组队或先去同阶推荐图！）",
                            target_map,
                            ex,
                            ey,
                            xlqy3_shared::v3::currency::format_money_zh(policy.recommended_cp_min),
                            xlqy3_shared::v3::currency::format_money_zh(policy.recommended_cp_optimal),
                            xlqy3_shared::v3::currency::format_money_zh(cp.total_cp),
                        ),
                        MapDifficultyStatus::Stretch => xlqy3_shared::tr!(
                            "土地卷轴已送达「{}」门口 [{}, {}]！【越级高压】推荐战力 {}~{}，当前战力 {}（建议开启 24h 附魔或服用战力翻倍丹攻坚）",
                            target_map,
                            ex,
                            ey,
                            xlqy3_shared::v3::currency::format_money_zh(policy.recommended_cp_min),
                            xlqy3_shared::v3::currency::format_money_zh(policy.recommended_cp_optimal),
                            xlqy3_shared::v3::currency::format_money_zh(cp.total_cp),
                        ),
                        _ => xlqy3_shared::tr!(
                            "土地卷轴已送达「{}」（{}）门口 [{}, {}]！（爆率 {:.2}x · 金词条 {:.2}x · 稀有 {:.2}x）",
                            target_map,
                            policy.tier_label,
                            ex,
                            ey,
                            policy.equip_drop_mult,
                            policy.gold_affix_mult,
                            policy.rare_drop_mult,
                        ),
                    };
                }
            }
        }

        let newly_unlocked = self.sync_player_titles(player, now_ms);
        if ok && !newly_unlocked.is_empty() {
            let names: Vec<&str> = newly_unlocked
                .iter()
                .map(|u| u.title_name.as_str())
                .collect();
            let suffix = xlqy3_shared::tr!("【称号解锁】获得称号「{}」！", names.join("、"));
            if message.is_empty() {
                message = suffix;
            } else {
                message = format!("{message} {suffix}");
            }
        }

        let state = self.build_wire_state(player, now_ms, ok, message);
        (state, teleport)
    }

    /// Refresh live V3 24h enchant & pet-bound 灵泉 countdown seconds on an `ItemSlot`
    /// right before sending it over the wire (`VendingView` or `InventoryUpdate`).
    pub fn refresh_slot_v3_timers(slot: &mut xlqy3_shared::models::ItemSlot, now_ms: u64) {
        if slot.v3_enchant_expires_ms > 0 {
            slot.v3_enchant_remaining_secs =
                slot.v3_enchant_expires_ms.saturating_sub(now_ms) / 1_000;
            if slot.v3_enchant_remaining_secs == 0 {
                slot.v3_enchant_label.clear();
            }
        }
        if slot.pet_spring_expires_ms > 0 {
            slot.v3_pet_spring_remaining_secs =
                slot.pet_spring_expires_ms.saturating_sub(now_ms) / 1_000;
        }
    }

    /// Authoritatively move a V3 Infinite Equipment Bag item (`ListEquipToStall`)
    /// or tradable V3 Infinite Vault stack item (`ListStackToStall`) onto the
    /// player's live `inventory.sale` stall grid, carrying innate affixes and
    /// live ticking 24h enchant / pet-bound 灵泉 metadata into buyer tooltips.
    pub fn handle_stall_list_action(
        &mut self,
        player: &mut PlayerState,
        catalogue: &crate::items::ItemCatalogue,
        now_ms: u64,
        action: V3ActionKind,
        param_str: &str,
        param_u64: u64,
    ) -> (V3StateWire, bool) {
        self.ensure_player_record(player);
        let name = player.name.clone();
        let mut ok = true;
        let mut message = String::new();
        let mut inventory_changed = false;

        if player.on_sale {
            ok = false;
            message = xlqy3_shared::tr!("摆摊中无法上架新物品，请先点击「收摊」后再调整摊位货品").into();
            return (self.build_wire_state(player, now_ms, ok, message), false);
        }

        let Some(free_slot) = player.inventory.sale.iter().position(Option::is_none) else {
            ok = false;
            message = xlqy3_shared::tr!("我的摊位已满（最多 64 格），请先腾出空位").into();
            return (self.build_wire_state(player, now_ms, ok, message), false);
        };

        match action {
            V3ActionKind::ListEquipToStall => {
                if let Some(rec) = self.players.get_mut(&name) {
                    if let Some(mut eq) = rec.bag.remove_equipment_by_uid(param_u64) {
                        if eq.item_uid == 0 || rec.bag.stalled_equips.contains_key(&eq.item_uid) {
                            eq.item_uid = rec.bag.alloc_uid();
                        }
                        let def_name = catalogue
                            .definition(&eq.name)
                            .filter(|d| d.behavior.can_trade && d.kind.source_id != 14)
                            .map(|d| d.name.clone())
                            .or_else(|| {
                                let target_kind = eq.slot_kind.min(6);
                                catalogue
                                    .definitions()
                                    .find(|d| {
                                        d.kind.equipment
                                            && d.kind.source_id == target_kind
                                            && d.behavior.can_trade
                                    })
                                    .map(|d| d.name.clone())
                            })
                            .unwrap_or_else(|| "青锋剑".to_owned());
                        match catalogue.new_slot(&def_name, 1) {
                            Ok(mut slot) => {
                                slot.item_uid = eq.item_uid;
                                slot.item_class = eq.tier as i32;
                                slot.quality = 4;
                                slot.enchant = eq.enhance_stars;
                                slot.identified = true;
                                slot.bound = false;
                                slot.v3_innate_affixes = eq
                                    .affixes
                                    .iter()
                                    .map(|a| {
                                        let prefix = if a.is_gold {
                                            xlqy3_shared::tr!("★ 天生：")
                                        } else {
                                            xlqy3_shared::tr!("• 天生：")
                                        };
                                        format!("{prefix}{} +{}{}", a.label, a.value, a.unit)
                                    })
                                    .collect();
                                if let Some(enc) =
                                    eq.temp_enchant.as_ref().filter(|e| e.is_active(now_ms))
                                {
                                    slot.v3_enchant_label =
                                        format!("{} +{}{}", enc.label, enc.value, enc.unit);
                                    slot.v3_enchant_expires_ms = enc.expires_at_ms;
                                    slot.v3_enchant_remaining_secs = enc.remaining_seconds(now_ms);
                                }
                                let eq_name = eq.name.clone();
                                rec.bag.stalled_equips.insert(eq.item_uid, eq);
                                player.inventory.sale[free_slot] = Some(slot);
                                let _ = self.store.save_player(rec, now_ms);
                                inventory_changed = true;
                                message = xlqy3_shared::tr!(
                                    "已将「{}」上架至摊位第 {} 格，请右键标价后摆摊",
                                    eq_name,
                                    free_slot + 1
                                );
                            }
                            Err(_) => {
                                rec.bag.add_equipment(eq);
                                ok = false;
                                message = xlqy3_shared::tr!("无法构造摆摊装备实例").into();
                            }
                        }
                    } else {
                        ok = false;
                        message = xlqy3_shared::tr!("未在无限装备背包中找到该装备").into();
                    }
                }
            }
            V3ActionKind::ListStackToStall => {
                let item_name = param_str.trim();
                let tradable_def = catalogue
                    .definition(item_name)
                    .filter(|d| d.behavior.can_trade && d.kind.source_id != 14);
                if tradable_def.is_none() {
                    ok = false;
                    message = xlqy3_shared::tr!(
                        fmt "「{item_name}」为绑定或不可交易物品，无法摆摊上架"
                    );
                } else if let Some(rec) = self.players.get_mut(&name) {
                    if let Some(pos) = rec
                        .bag
                        .item_bag
                        .iter()
                        .position(|s| s.name == item_name && !s.bound && s.quantity > 0)
                    {
                        let avail = rec.bag.item_bag[pos].quantity;
                        let spring_ms = rec.bag.item_bag[pos].pet_spring_expires_ms;
                        let take = if param_u64 == 0 {
                            avail.min(99)
                        } else {
                            param_u64.min(avail).min(99)
                        };
                        match catalogue.new_slot(item_name, take as u16) {
                            Ok(mut slot) => {
                                slot.bound = false;
                                if spring_ms > now_ms {
                                    slot.pet_spring_expires_ms = spring_ms;
                                    slot.v3_pet_spring_remaining_secs =
                                        (spring_ms - now_ms) / 1_000;
                                }
                                rec.bag.item_bag[pos].quantity =
                                    rec.bag.item_bag[pos].quantity.saturating_sub(take);
                                if rec.bag.item_bag[pos].quantity == 0 {
                                    rec.bag.item_bag.remove(pos);
                                }
                                player.inventory.sale[free_slot] = Some(slot);
                                let _ = self.store.save_player(rec, now_ms);
                                inventory_changed = true;
                                message = xlqy3_shared::tr!(
                                    "已将「{}×{}」上架至摊位第 {} 格，请右键标价后摆摊",
                                    item_name,
                                    take,
                                    free_slot + 1
                                );
                            }
                            Err(_) => {
                                ok = false;
                                message = xlqy3_shared::tr!("无法构造摆摊物品实例").into();
                            }
                        }
                    } else {
                        ok = false;
                        message = xlqy3_shared::tr!(fmt "背包中没有可交易的「{item_name}」");
                    }
                }
            }
            _ => {
                ok = false;
                message = xlqy3_shared::tr!("不支持的摆摊上架操作").into();
            }
        }

        (
            self.build_wire_state(player, now_ms, ok, message),
            inventory_changed,
        )
    }

    /// Authoritatively summon/equip a pet (slot `equip[9]`) or mount (`equip[8]`)
    /// directly from the player's V3 Infinite Vault (`item_bag`), swapping any
    /// previously equipped pet/mount back into `item_bag` with its bound status and
    /// pet-bound 灵泉 timer intact.
    pub fn handle_summon_v3_pet(
        &mut self,
        player: &mut PlayerState,
        catalogue: &crate::items::ItemCatalogue,
        now_ms: u64,
        item_uid: u64,
        name_hint: &str,
    ) -> (V3StateWire, bool) {
        self.ensure_player_record(player);
        let cfg = v3_config::current();
        let player_name = player.name.clone();
        let mut ok = true;
        let mut message = String::new();
        let mut changed = false;

        if let Some(rec) = self.players.get_mut(&player_name) {
            let pos = if item_uid > 0 {
                rec.bag.item_bag.iter().position(|s| {
                    s.item_uid == item_uid
                        && s.category == ItemCategory::PetsMounts
                        && s.quantity > 0
                })
            } else if !name_hint.is_empty() {
                rec.bag.item_bag.iter().position(|s| {
                    s.name == name_hint
                        && s.category == ItemCategory::PetsMounts
                        && s.quantity > 0
                })
            } else {
                None
            };

            if let Some(idx) = pos {
                let target_name = rec.bag.item_bag[idx].name.clone();
                let target_bound = rec.bag.item_bag[idx].bound;
                let target_spring_ms = rec.bag.item_bag[idx].pet_spring_expires_ms;
                let target_uid = rec.bag.item_bag[idx].item_uid;
                let Some(def) = catalogue.definition(&target_name) else {
                    ok = false;
                    message = xlqy3_shared::tr!(fmt "未找到「{target_name}」的物品定义，无法召唤");
                    return (self.build_wire_state(player, now_ms, ok, message), false);
                };
                let kind_id = def.kind.source_id;
                if kind_id != 8 && kind_id != 10 {
                    ok = false;
                    message = xlqy3_shared::tr!(fmt "「{target_name}」不是可出战宠物或坐骑");
                    return (self.build_wire_state(player, now_ms, ok, message), false);
                }
                match catalogue.new_slot(&target_name, 1) {
                    Ok(mut slot) => {
                        slot.item_uid = target_uid;
                        if slot.source_instance_id == 0 {
                            slot.source_instance_id = target_uid.max(1);
                        }
                        slot.bound = target_bound;
                        if kind_id == 8 {
                            let is_mythic = cfg
                                .pets_gacha
                                .gacha
                                .mythic_pool
                                .iter()
                                .any(|m| m == &target_name);
                            slot.item_class = if is_mythic { 4 } else { 3 };
                            slot.pet_level = slot.pet_level.max(85);
                            slot.pet_life = slot.pet_life.max(30_000);
                            slot.pet_faith = slot.pet_faith.max(220);
                            if target_spring_ms > now_ms {
                                slot.pet_spring_expires_ms = target_spring_ms;
                                slot.v3_pet_spring_remaining_secs =
                                    (target_spring_ms - now_ms) / 1_000;
                            }
                            if let Some(prev) = player.inventory.equip[9].replace(slot) {
                                rec.bag.add_item(
                                    prev.name,
                                    8,
                                    1,
                                    prev.bound,
                                    prev.pet_spring_expires_ms,
                                    0,
                                    vec![],
                                );
                            }
                            if is_mythic {
                                let _ = unlock_title(
                                    &mut rec.titles,
                                    &cfg.titles,
                                    "first_mythic_pet",
                                    now_ms,
                                );
                                if !rec.titles.progress.mythic_pets_seen.contains(&target_name) {
                                    rec.titles.progress.mythic_pets_seen.push(target_name.clone());
                                }
                                if rec.titles.progress.mythic_pets_seen.len() >= 6 {
                                    let _ = unlock_title(
                                        &mut rec.titles,
                                        &cfg.titles,
                                        "all_six_mythic_pets",
                                        now_ms,
                                    );
                                }
                            }
                            let passive_note = active_mythic_passive(&target_name, &cfg.pets_gacha)
                                .map(|p| {
                                    let mut parts: Vec<String> = Vec::new();
                                    if p.boss_damage_pct > 0 {
                                        parts.push(xlqy3_shared::tr!("Boss伤害+{}%", p.boss_damage_pct));
                                    }
                                    if p.guaranteed_crit_every_n_hits > 0 {
                                        parts.push(xlqy3_shared::tr!(
                                            "每{}击必暴",
                                            p.guaranteed_crit_every_n_hits
                                        ));
                                    }
                                    if p.lifesteal_pct > 0 {
                                        parts.push(xlqy3_shared::tr!("吸血+{}%", p.lifesteal_pct));
                                    }
                                    if p.damage_reduce_pct > 0 {
                                        parts.push(xlqy3_shared::tr!("减伤+{}%", p.damage_reduce_pct));
                                    }
                                    if p.wuxing_atk_pct > 0 {
                                        parts.push(xlqy3_shared::tr!("五行攻+{}%", p.wuxing_atk_pct));
                                    }
                                    if p.kill_money_bonus_pct > 0 {
                                        parts.push(xlqy3_shared::tr!("刷怪钱+{}%", p.kill_money_bonus_pct));
                                    }
                                    if p.recycle_money_bonus_pct > 0 {
                                        parts.push(xlqy3_shared::tr!(
                                            "回收钱+{}%",
                                            p.recycle_money_bonus_pct
                                        ));
                                    }
                                    if p.equip_drop_bonus_pct > 0 {
                                        parts.push(xlqy3_shared::tr!("爆率+{}%", p.equip_drop_bonus_pct));
                                    }
                                    if p.all_stats_pct > 0 {
                                        parts.push(xlqy3_shared::tr!("全属性+{}%", p.all_stats_pct));
                                    }
                                    if p.pity_step_speedup_pct > 0 {
                                        parts.push(xlqy3_shared::tr!(
                                            "保底加速+{}%",
                                            p.pity_step_speedup_pct
                                        ));
                                    }
                                    if parts.is_empty() {
                                        String::new()
                                    } else {
                                        xlqy3_shared::tr!("（神兽被动：{}）", parts.join(" · "))
                                    }
                                })
                                .unwrap_or_default();
                            message = xlqy3_shared::tr!(fmt "已召唤【{target_name}】出战！{passive_note}");
                        } else {
                            if let Some(prev) = player.inventory.equip[8].replace(slot) {
                                rec.bag.add_item(prev.name, 10, 1, prev.bound, 0, 0, vec![]);
                            }
                            message = xlqy3_shared::tr!(fmt "已乘骑坐骑【{target_name}】！");
                        }

                        // Consume 1 unit from `item_bag` (look up by uid again in case swap appended).
                        if let Some(rm_pos) =
                            rec.bag.item_bag.iter().position(|s| s.item_uid == target_uid)
                        {
                            rec.bag.item_bag[rm_pos].quantity =
                                rec.bag.item_bag[rm_pos].quantity.saturating_sub(1);
                            if rec.bag.item_bag[rm_pos].quantity == 0 {
                                rec.bag.item_bag.remove(rm_pos);
                            }
                        }
                        let _ = self.store.save_player(rec, now_ms);
                        changed = true;
                    }
                    Err(_) => {
                        ok = false;
                        message = xlqy3_shared::tr!(fmt "无法创建「{target_name}」的出战实例");
                    }
                }
            } else {
                ok = false;
                message = xlqy3_shared::tr!("背包中未找到该伙伴").into();
            }
        }

        let _ = self.sync_player_titles(player, now_ms);
        (
            self.build_wire_state(player, now_ms, ok, message),
            changed,
        )
    }

    /// Reclaim a V3 equipment from `Sale` (or any lingering proxy in `Bag`):
    /// pops it from `stalled_equips`, removes the proxy `ItemSlot` from both
    /// `player.inventory.sale` and `player.inventory.bag`, and restores the exact
    /// `V3EquipmentItem` back into `equip_bag`.
    pub fn reclaim_stalled_equip(
        &mut self,
        player: &mut PlayerState,
        item_uid: u64,
        now_ms: u64,
    ) -> bool {
        if item_uid == 0 {
            return false;
        }
        self.ensure_player_record(player);
        let name = player.name.clone();
        let Some(rec) = self.players.get_mut(&name) else {
            return false;
        };
        let Some(eq) = rec.bag.stalled_equips.remove(&item_uid) else {
            return false;
        };
        for slot in player
            .inventory
            .sale
            .iter_mut()
            .chain(player.inventory.bag.iter_mut())
        {
            if slot.as_ref().is_some_and(|s| s.item_uid == item_uid) {
                *slot = None;
            }
        }
        rec.bag.add_equipment(eq);
        let _ = self.store.save_player(rec, now_ms);
        true
    }

    /// Prepare an atomic V3 stalled-equipment purchase BEFORE SQLite commit:
    /// strips the temporary proxy `ItemSlot` from `buyer.inventory.bag` and
    /// builds updated `(buyer_v3, seller_v3)` snapshots with a fresh monotonic
    /// non-colliding UID for the buyer (without mutating `self.players` until
    /// the unified SQLite transaction commits!).
    pub fn plan_stalled_equip_sale(
        &mut self,
        buyer: &mut PlayerState,
        seller: &PlayerState,
        item_uid: u64,
    ) -> Option<(V3PlayerRecord, V3PlayerRecord)> {
        if item_uid == 0 {
            return None;
        }
        self.ensure_player_record(buyer);
        self.ensure_player_record(seller);
        let mut seller_rec = self.players.get(&seller.name)?.clone();
        let mut eq = seller_rec.bag.stalled_equips.remove(&item_uid)?;
        seller_rec.money = seller.gold;
        let mut buyer_rec = self.players.get(&buyer.name)?.clone();
        buyer_rec.money = buyer.gold;
        // Always allocate a fresh UID inside buyer's own namespace (prevents
        // collision with buyer's equip_bag or stalled_equips across restarts).
        eq.item_uid = 0;
        buyer_rec.bag.add_equipment(eq);
        for slot in &mut buyer.inventory.bag {
            if slot.as_ref().is_some_and(|s| s.item_uid == item_uid) {
                *slot = None;
                break;
            }
        }
        Some((buyer_rec, seller_rec))
    }

    /// Install already-committed `(buyer_v3, seller_v3)` snapshots into memory
    /// after `db::save_two_players_and_v3_if_revisions` succeeded.
    pub fn apply_committed_stalled_equip_sale(
        &mut self,
        buyer_rec: V3PlayerRecord,
        seller_rec: V3PlayerRecord,
    ) {
        self.players.insert(seller_rec.player_name.clone(), seller_rec);
        self.players.insert(buyer_rec.player_name.clone(), buyer_rec);
    }

    /// Atomically transfer a purchased V3 equipment from seller's `stalled_equips`
    /// into buyer's `V3InfiniteBag.equip_bag` (preserving innate affixes and live
    /// ticking 24h enchant!) and clear the temporary proxy `ItemSlot` from buyer's
    /// native bag.
    pub fn complete_stalled_equip_sale(
        &mut self,
        buyer: &mut PlayerState,
        seller: &mut PlayerState,
        item_uid: u64,
        now_ms: u64,
    ) -> bool {
        let Some((buyer_rec, seller_rec)) = self.plan_stalled_equip_sale(buyer, seller, item_uid)
        else {
            return false;
        };
        let _ = self.store.save_player(&seller_rec, now_ms);
        let _ = self.store.save_player(&buyer_rec, now_ms);
        self.apply_committed_stalled_equip_sale(buyer_rec, seller_rec);
        true
    }

    /// Hot-path live monster kill hook: rolls XLQY 3.0 4-layer dynamic drops,
    /// auto-identifies pure-random innate affixes, applies 寻道大千 auto-filter/
    /// auto-recycle, enqueues async WAL persistence, and returns only the
    /// optional system chat notice without building an unused `V3StateWire`.
    pub fn on_live_monster_kill_notice<R: Rng + ?Sized>(
        &mut self,
        player: &mut PlayerState,
        map_name: &str,
        npc_name: &str,
        now_ms: u64,
        rng: &mut R,
    ) -> Option<String> {
        self.ensure_player_record(player);
        let name = player.name.clone();
        let mut notice = None;
        if let Some(mut rec) = self.players.remove(&name) {
            rec.money = player.gold;
            let is_central = v3_config::current()
                .map_policy
                .maps
                .iter()
                .find(|m| m.map_name == map_name)
                .map(|m| m.track == xlqy3_shared::v3::config::MapTrack::CentralChina)
                .unwrap_or(false);
            let source_key = if is_central {
                "central_normal"
            } else {
                "east_normal"
            };
            let central_grade = is_central.then_some("normal");
            let pool: [(&str, u8); 6] = [
                ("青锋剑", 0),
                ("玄铁盔", 1),
                ("流云甲", 2),
                ("碧玉护腕", 4),
                ("疾风靴", 5),
                ("灵犀戒", 6),
            ];
            let (base_name, slot_kind) = pool[rng.gen_range(0..pool.len())];
            let outcome = self.process_monster_kill(
                &mut rec,
                now_ms,
                map_name,
                source_key,
                central_grade,
                base_name,
                slot_kind,
                u16::from(player.level.max(1)),
                None,
                rng,
            );
            player.gold = rec.money;
            if outcome.auto_recycled.recycled_count > 0 {
                player.numen = player
                    .numen
                    .saturating_add(outcome.auto_recycled.numen_gained as i32);
                notice = Some(xlqy3_shared::tr!(
                    "【自动回收】击杀「{}」掉落装备已回收，获得 {} 钱、{} 元神",
                    npc_name,
                    xlqy3_shared::v3::currency::format_money_zh(outcome.auto_recycled.money_gained),
                    outcome.auto_recycled.numen_gained
                ));
            } else if let Some(eq) = outcome.kept_equipment.first() {
                let gold_cnt = eq.affixes.iter().filter(|a| a.is_gold).count();
                notice = Some(xlqy3_shared::tr!(
                    "【极品掉落】击杀「{}」自动鉴定获得「{}」（词条{}条，金词条{}条），已存入背包！",
                    npc_name,
                    eq.name,
                    eq.affixes.len(),
                    gold_cnt
                ));
            }
            let _ = self.store.save_player(&rec, now_ms);
            self.players.insert(name, rec);
        }
        notice
    }

    /// Live monster kill hook returning both the optional system chat notice
    /// and a fresh `V3StateWire` snapshot.
    pub fn on_live_monster_kill<R: Rng + ?Sized>(
        &mut self,
        player: &mut PlayerState,
        map_name: &str,
        npc_name: &str,
        now_ms: u64,
        rng: &mut R,
    ) -> (Option<String>, V3StateWire) {
        let notice = self.on_live_monster_kill_notice(player, map_name, npc_name, now_ms, rng);
        let state = self.build_wire_state(player, now_ms, true, notice.clone().unwrap_or_default());
        (notice, state)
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
                    is_rare: false,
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
            }
        }
        if cfg.world_bosses.simultaneous_rare_wave {
            let wave_due = self.next_rare_wave_ms.map_or(true, |t| now_ms >= t);
            if wave_due && !cfg.world_bosses.rare_world_bosses.is_empty() {
                let mut spawned_maps = Vec::new();
                let mut wave_lines = Vec::new();
                for rb in &cfg.world_bosses.rare_world_bosses {
                    let entry = self
                        .bosses
                        .entry(rb.id.clone())
                        .or_insert_with(|| LiveBossInstance {
                            boss_id: rb.id.clone(),
                            name: rb.name.clone(),
                            map_name: rb.map_name.clone(),
                            coord: rb.spawn_points[0],
                            is_rare: true,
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
                let wave_mins = cfg
                    .world_bosses
                    .rare_wave_interval_minutes
                    .max(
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
                        is_rare: true,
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
                }
            }
        }

        broadcasts
    }

    /// Record damage against a live World Boss, applying `齐天大圣` +15% Boss
    /// damage passive if active. Strictly individual (no party aggregation).
    pub fn record_boss_damage(
        &mut self,
        boss_id: &str,
        attacker_name: &str,
        raw_damage: u64,
        active_pet_name: Option<&str>,
    ) -> Result<u64, String> {
        let cfg = v3_config::current();
        let boss = self
            .bosses
            .get_mut(boss_id)
            .ok_or_else(|| format!("unknown boss {boss_id}"))?;
        if !boss.alive {
            return Err("Boss 尚未刷新或已被击杀".into());
        }
        let bonus_pct = active_pet_name
            .and_then(|n| active_mythic_passive(n, &cfg.pets_gacha))
            .map(|p| p.boss_damage_pct)
            .unwrap_or(0);
        let final_dmg = ((raw_damage as f64) * (1.0 + (bonus_pct.max(0) as f64) / 100.0)).round() as u64;
        boss.damage_ledger.record_damage(attacker_name, final_dmg);
        Ok(final_dmg)
    }

    /// Finalize a World Boss kill, awarding loot strictly to the individual
    /// highest-damage player and scheduling respawn with dynamic weekend/holiday speedup.
    pub fn finish_boss_kill<R: Rng + ?Sized>(
        &mut self,
        boss_id: &str,
        now_ms: u64,
        rng: &mut R,
    ) -> Result<BossKillOutcome, String> {
        let cfg = v3_config::current();
        let board = build_sky_board_snapshot(now_ms, &cfg.dynamic_rates);
        let boss = self
            .bosses
            .get_mut(boss_id)
            .ok_or_else(|| format!("unknown boss {boss_id}"))?;
        if !boss.alive {
            return Err("Boss 已死亡".into());
        }
        let (owner_name, _) = boss
            .damage_ledger
            .owner()
            .ok_or_else(|| "无有效伤害归属".to_string())?;
        let owner = owner_name.to_string();
        boss.alive = false;

        if !boss.is_rare {
            let def = cfg
                .world_bosses
                .fixed_bosses
                .iter()
                .find(|b| b.id == boss_id)
                .ok_or_else(|| "missing fixed boss def".to_string())?;
            boss.next_spawn_ms = now_ms.saturating_add(effective_boss_respawn_ms(
                def.respawn_minutes,
                board.period.boss_respawn_mult,
            ));
            let loot = roll_fixed_boss_loot(
                def,
                board.period.gold_affix_mult,
                &cfg.equipment_rules,
                &cfg.dynamic_rates,
                &mut self.next_equip_uid,
                rng,
            );
            Ok(BossKillOutcome::Fixed { owner, loot })
        } else {
            let def = cfg
                .world_bosses
                .rare_world_bosses
                .iter()
                .find(|b| b.id == boss_id)
                .ok_or_else(|| "missing rare boss def".to_string())?;
            boss.next_spawn_ms = if cfg.world_bosses.simultaneous_rare_wave {
                self.next_rare_wave_ms.unwrap_or_else(|| {
                    now_ms.saturating_add(effective_boss_respawn_ms(
                        def.respawn_minutes,
                        board.period.boss_respawn_mult,
                    ))
                })
            } else {
                now_ms.saturating_add(effective_boss_respawn_ms(
                    def.respawn_minutes,
                    board.period.boss_respawn_mult,
                ))
            };
            let loot = roll_rare_world_boss_loot(def, &cfg.world_bosses, rng);
            Ok(BossKillOutcome::Rare { owner, loot })
        }
    }

    /// Settle a live killed World Boss entity (`v3_boss_<id>`) strictly to the
    /// individual highest-damage contributor (no party share), persisting drops
    /// straight into the winner's V3 infinite bag and returning `(owner, notice)`.
    pub fn settle_live_world_boss_kill<R: Rng + ?Sized>(
        &mut self,
        boss_id: &str,
        boss_name: &str,
        contributions: &[(String, u64, Option<String>)],
        now_ms: u64,
        rng: &mut R,
    ) -> Option<(String, String)> {
        for (player_name, dmg, pet) in contributions {
            let _ = self.record_boss_damage(boss_id, player_name, (*dmg).max(1), pet.as_deref());
        }
        let outcome = self.finish_boss_kill(boss_id, now_ms, rng).ok()?;
        let cfg = v3_config::current();
        let enhance_gem_name = cfg.equipment_rules.central_rare_drops.enhance_gem_name.clone();
        let divine_shard_name = cfg
            .equipment_rules
            .tier_upgrades
            .last()
            .map(|r| r.material_name.clone())
            .unwrap_or_default();
        let token_name = cfg.pets_gacha.gacha.token_item_name.clone();
        match outcome {
            BossKillOutcome::Fixed { owner, loot } => {
                let rec = self.ensure_record_by_name(&owner);
                let mut labels = Vec::new();
                for mut eq in loot.equipment {
                    let gold_cnt = eq.affixes.iter().filter(|a| a.is_gold).count();
                    labels.push(xlqy3_shared::tr!(
                        "[神器] {}({}词条/{}金)",
                        eq.name,
                        eq.affixes.len(),
                        gold_cnt
                    ));
                    // Always allocate per-player monotonic UID (never rely on
                    // transient global counter that resets to 10_000 on restart).
                    eq.item_uid = 0;
                    rec.bag.add_equipment(eq);
                }
                if loot.enhance_gems > 0 && !enhance_gem_name.is_empty() {
                    labels.push(format!("{enhance_gem_name}×{}", loot.enhance_gems));
                    rec.bag.add_item(
                        enhance_gem_name.clone(),
                        0,
                        u64::from(loot.enhance_gems),
                        false,
                        0,
                        0,
                        Vec::new(),
                    );
                }
                let _ = unlock_title(&mut rec.titles, &cfg.titles, "boss_slayer_fixed", now_ms);
                let _ = unlock_title(&mut rec.titles, &cfg.titles, "first_divine_drop", now_ms);
                let snapshot = rec.clone();
                let _ = self.store.save_player(&snapshot, now_ms);
                let notice = xlqy3_shared::tr!(
                    "【世界Boss击杀】「{}」以最高伤害独享「{}」归属，必爆 {}！",
                    owner,
                    boss_name,
                    labels.join(" + ")
                );
                Some((owner, notice))
            }
            BossKillOutcome::Rare { owner, loot } => {
                let rec = self.ensure_record_by_name(&owner);
                let mut labels = Vec::new();
                if let Some((mount_name, affixes)) = loot.mount_drop {
                    labels.push(xlqy3_shared::tr!(
                        "特殊坐骑「{}」({}词条)",
                        mount_name,
                        affixes.len()
                    ));
                    rec.bag.add_item(mount_name, 9, 1, false, 0, 0, affixes);
                    let _ = unlock_title(&mut rec.titles, &cfg.titles, "boss_affix_mount", now_ms);
                }
                let _ = unlock_title(&mut rec.titles, &cfg.titles, "boss_slayer_rare", now_ms);
                if loot.beast_tokens > 0 {
                    labels.push(format!("{token_name}×{}", loot.beast_tokens));
                    rec.bag.add_item(
                        token_name.clone(),
                        0,
                        u64::from(loot.beast_tokens),
                        false,
                        0,
                        0,
                        Vec::new(),
                    );
                }
                if loot.divine_shards > 0 && !divine_shard_name.is_empty() {
                    labels.push(format!("{divine_shard_name}×{}", loot.divine_shards));
                    rec.bag.add_item(
                        divine_shard_name.clone(),
                        0,
                        u64::from(loot.divine_shards),
                        false,
                        0,
                        0,
                        Vec::new(),
                    );
                }
                if loot.enhance_gems > 0 && !enhance_gem_name.is_empty() {
                    labels.push(format!("{enhance_gem_name}×{}", loot.enhance_gems));
                    rec.bag.add_item(
                        enhance_gem_name.clone(),
                        0,
                        u64::from(loot.enhance_gems),
                        false,
                        0,
                        0,
                        Vec::new(),
                    );
                }
                let snapshot = rec.clone();
                let _ = self.store.save_player(&snapshot, now_ms);
                let notice = xlqy3_shared::tr!(
                    "【全服稀有大Boss击杀】「{}」以最高伤害独享「{}」归属，爆出 {}！",
                    owner,
                    boss_name,
                    labels.join(" + ")
                );
                Some((owner, notice))
            }
        }
    }

    /// Process a monster kill directly into a player's `V3PlayerRecord` (infinite
    /// bag + 寻道大千 auto-recycle + 6 mythic pet passives + 华中 rare drops).
    #[allow(clippy::too_many_arguments)]
    pub fn process_monster_kill<R: Rng + ?Sized>(
        &mut self,
        player: &mut V3PlayerRecord,
        now_ms: u64,
        map_name: &str,
        source_key: &str,
        central_grade: Option<&str>,
        base_equip_name: &str,
        slot_kind: u8,
        level: u16,
        active_pet_name: Option<&str>,
        rng: &mut R,
    ) -> MonsterKillLootOutcome {
        let cfg = v3_config::current();
        prune_expired_titles(&mut player.titles, now_ms);
        let title_summary = compute_effective_titles(&player.titles, &cfg.titles, now_ms);
        let title_drop_bonus = title_summary.total_bonus.drop_rate_pct.round() as i32;
        let passive = active_pet_name.and_then(|n| active_mythic_passive(n, &cfg.pets_gacha));
        let drop_bonus = passive
            .map(|p| p.equip_drop_bonus_pct)
            .unwrap_or(0)
            .saturating_add(title_drop_bonus);
        let recycle_bonus = passive.map(|p| p.recycle_money_bonus_pct).unwrap_or(0);
        let pity_speedup = passive.map(|p| p.pity_step_speedup_pct).unwrap_or(0);

        let uid = player.bag.alloc_uid();
        let outcome = resolve_monster_kill_loot(
            now_ms,
            map_name,
            source_key,
            central_grade,
            uid,
            base_equip_name,
            slot_kind,
            level,
            &player.filter_rule,
            &mut player.soft_pity,
            drop_bonus,
            recycle_bonus,
            pity_speedup,
            rng,
        );

        let is_central = central_grade.is_some();
        for eq in &outcome.kept_equipment {
            let gold_cnt = eq.affixes.iter().filter(|a| a.is_gold).count();
            if is_central && gold_cnt > 0 {
                let _ = unlock_title(&mut player.titles, &cfg.titles, "first_huazhong_gold", now_ms);
            }
            if eq.tier == EquipTier::Divine {
                let _ = unlock_title(&mut player.titles, &cfg.titles, "first_divine_drop", now_ms);
                if gold_cnt >= 3 {
                    let _ = unlock_title(
                        &mut player.titles,
                        &cfg.titles,
                        "triple_gold_artisan",
                        now_ms,
                    );
                }
            }
            player.bag.add_equipment(eq.clone());
        }
        if outcome.auto_recycled.recycled_count > 0 {
            player.titles.progress.recycled_equips_total = player
                .titles
                .progress
                .recycled_equips_total
                .saturating_add(outcome.auto_recycled.recycled_count as u64);
            if player.titles.progress.recycled_equips_total >= 100 {
                let _ = unlock_title(&mut player.titles, &cfg.titles, "recycle_100", now_ms);
            }
        }
        let cap = cfg.economy.currency.max_balance;
        let caps_cfg = &cfg.economy_cycle.daily_core_caps;
        if outcome.auto_recycled.money_gained > 0 {
            credit_money(&mut player.money, outcome.auto_recycled.money_gained, cap);
        }
        if outcome.auto_recycled.divine_shards > 0 {
            let (granted, _) = player.daily_caps.claim(
                now_ms,
                DailyCoreCapKind::DivineShardRecycle,
                outcome.auto_recycled.divine_shards,
                caps_cfg,
            );
            if granted > 0 {
                player.bag.add_item("神器碎片", 0, granted as u64, false, 0, 0, vec![]);
            }
        }
        if outcome.auto_recycled.enhance_gem_shards > 0 {
            player.bag.add_item("强化宝石碎片", 0, outcome.auto_recycled.enhance_gem_shards as u64, false, 0, 0, vec![]);
        }
        if outcome.enhance_gems > 0 {
            let (granted, _) = player.daily_caps.claim(
                now_ms,
                DailyCoreCapKind::EnhanceGem,
                outcome.enhance_gems,
                caps_cfg,
            );
            if granted > 0 {
                player.bag.add_item("强化宝石", 0, granted as u64, false, 0, 0, vec![]);
            }
        }
        for name in &outcome.rare_consumables {
            if let Some(cap_kind) = cap_kind_for_rare_consumable(name) {
                let (granted, _) = player.daily_caps.claim(now_ms, cap_kind, 1, caps_cfg);
                if granted == 0 {
                    continue;
                }
            }
            player.bag.add_item(name.clone(), 0, 1, false, 0, 0, vec![]);
        }
        if outcome.bonus_beast_tokens > 0 {
            let (granted, _) = player.daily_caps.claim(
                now_ms,
                DailyCoreCapKind::BeastToken,
                outcome.bonus_beast_tokens,
                caps_cfg,
            );
            if granted > 0 {
                player.bag.add_item("天兽令", 0, granted as u64, false, 0, 0, vec![]);
            }
        }
        outcome
    }

    /// Atomically move stackable units of `item_name` from `player.inventory.bag`
    /// into `rec.bag` so items bought from 藏珍阁 or player stalls are usable in
    /// V3 crafting/repair/upgrade without ever duplicating them.
    pub fn absorb_legacy_bag_item(
        player: &mut PlayerState,
        rec: &mut V3PlayerRecord,
        item_name: &str,
    ) -> u64 {
        if item_name.is_empty() {
            return 0;
        }
        let mut moved = 0u64;
        for slot in &mut player.inventory.bag {
            let take = match slot {
                Some(it) if it.name == item_name && it.quantity > 0 && it.item_uid == 0 => {
                    Some((it.kind, u64::from(it.quantity), it.bound, it.expires_at_ms, it.pet_spring_expires_ms))
                }
                _ => None,
            };
            if let Some((kind, qty, bound, expires_at_ms, pet_spring_expires_ms)) = take {
                *slot = None;
                rec.bag.add_item(
                    item_name,
                    kind,
                    qty,
                    bound,
                    expires_at_ms,
                    pet_spring_expires_ms,
                    vec![],
                );
                moved = moved.saturating_add(qty);
            }
        }
        moved
    }

    /// Authoritative hook called ONLY when a player genuinely clears a real
    /// 通天塔 dungeon combat floor (`session/instance.rs::apply_floor_clear`).
    /// Updates weekly leaderboard and grants weekly-first-clear rewards once per
    /// newly reached floor (idempotent: re-clearing the same or lower floor
    /// never grants duplicate money or 神器碎片).
    pub fn record_authoritative_tower_floor_clear(
        &mut self,
        player: &mut PlayerState,
        floor: u32,
        elapsed_ms: u64,
        now_ms: u64,
    ) -> String {
        let cfg = v3_config::current();
        self.ensure_player_record(player);
        let name = player.name.clone();
        let week_key = Self::current_week_key(now_ms);
        let prev_best = self
            .cached_tower_week(&week_key)
            .into_iter()
            .find(|e| e.player_name == name)
            .map(|e| e.highest_floor)
            .unwrap_or(0);
        let clamped_floor = floor.clamp(1, 30);
        let prof = match player.profession as u8 {
            0 => "释家",
            1 => "儒家",
            _ => "道家",
        };
        self.record_tower_entry_cached(
            &week_key,
            TowerRankingEntry {
                player_name: name.clone(),
                profession: prof.into(),
                highest_floor: clamped_floor,
                clear_time_ms: elapsed_ms.max(1_000),
            },
        );
        if clamped_floor > prev_best {
            let reward_money = 15_000 * u64::from(clamped_floor);
            credit_money(&mut player.gold, reward_money, cfg.economy.currency.max_balance);
            if let Some(rec) = self.players.get_mut(&name) {
                rec.money = player.gold;
                rec.bag.add_item("神器碎片", 1, 1, false, 0, 0, vec![]);
                if clamped_floor >= 10 {
                    let _ = unlock_title(&mut rec.titles, &cfg.titles, "tower_floor_10", now_ms);
                }
                if clamped_floor >= 20 {
                    let _ = unlock_title(&mut rec.titles, &cfg.titles, "tower_floor_20", now_ms);
                }
                if clamped_floor >= 30 {
                    let _ = unlock_title(&mut rec.titles, &cfg.titles, "tower_floor_30", now_ms);
                }
                let _ = self.store.save_player(rec, now_ms);
            }
            xlqy3_shared::tr!(
                "【通天塔本周首通】第 {} 层通关！获得 {} 钱与神器碎片×1，已更新本周排行榜",
                clamped_floor,
                xlqy3_shared::v3::currency::format_money_zh(reward_money)
            )
        } else {
            xlqy3_shared::tr!(fmt "通天塔第 {clamped_floor} 层通关成绩已同步至本周排行榜")
        }
    }

    /// Direct 「钱」 repair across all damaged equipped & bag items (optionally
    /// restricted to a single equipment tier). Uses config-driven tier repair costs.
    pub fn money_repair_equipped_and_bag(
        &mut self,
        player: &mut PlayerState,
        tier_filter: Option<EquipTier>,
        now_ms: u64,
    ) -> Result<String, String> {
        self.ensure_player_record(player);
        let name = player.name.clone();
        let mut damaged_count = 0u32;
        let mut total_cost = 0u64;
        for item in player
            .inventory
            .equip
            .iter()
            .chain(player.inventory.bag.iter())
            .flatten()
        {
            if item.wear_max <= 0 || item.wear >= item.wear_max {
                continue;
            }
            if let Some(tf) = tier_filter {
                if EquipTier::from_item_class(item.item_class.max(0) as u8) != tf {
                    continue;
                }
            }
            let cost = crate::v3_rules::item_money_repair_cost(item);
            damaged_count += 1;
            total_cost = total_cost.saturating_add(cost);
        }
        if damaged_count == 0 {
            return Ok(xlqy3_shared::tr!("装备耐久完好，无需修理").into());
        }
        if player.gold < total_cost {
            return Err(xlqy3_shared::tr!(
                "钱不足，修理 {} 件装备需要 {} 钱",
                damaged_count,
                xlqy3_shared::v3::currency::format_money_zh(total_cost)
            ));
        }
        player.gold -= total_cost;
        for item in player
            .inventory
            .equip
            .iter_mut()
            .chain(player.inventory.bag.iter_mut())
            .flatten()
        {
            if item.wear_max <= 0 || item.wear >= item.wear_max {
                continue;
            }
            if let Some(tf) = tier_filter {
                if EquipTier::from_item_class(item.item_class.max(0) as u8) != tf {
                    continue;
                }
            }
            item.wear = item.wear_max;
        }
        if let Some(rec) = self.players.get_mut(&name) {
            rec.money = player.gold;
            let _ = self.store.save_player(rec, now_ms);
        }
        Ok(xlqy3_shared::tr!(
            "已修理 {} 件装备，消耗 {} 钱",
            damaged_count,
            xlqy3_shared::v3::currency::format_money_zh(total_cost)
        ))
    }

    /// One-click repair across all damaged equipped & bag items.
    /// When money repair is enabled, deducts direct 「钱」; otherwise uses materials.
    pub fn material_repair_all_equipped_and_bag(
        &mut self,
        player: &mut PlayerState,
        now_ms: u64,
    ) -> Result<String, String> {
        if crate::v3_rules::is_money_repair_enabled() {
            return self.money_repair_equipped_and_bag(player, None, now_ms);
        }
        let cfg = v3_config::current();
        self.ensure_player_record(player);
        let name = player.name.clone();
        let rec = self
            .players
            .get_mut(&name)
            .ok_or_else(|| xlqy3_shared::tr!("玩家数据未初始化").to_string())?;
        for rule in &cfg.economy_cycle.material_repair.by_tier {
            Self::absorb_legacy_bag_item(player, rec, &rule.kit_item);
            for raw in &rule.fallback_materials {
                Self::absorb_legacy_bag_item(player, rec, &raw.item);
            }
        }
        let mut repaired = 0u32;
        let mut used_kits = 0u32;
        let mut used_raw = 0u32;
        let mut first_err: Option<String> = None;

        for slot in player
            .inventory
            .equip
            .iter_mut()
            .chain(player.inventory.bag.iter_mut())
        {
            let Some(item) = slot.as_mut() else { continue };
            if item.wear_max <= 0 || item.wear >= item.wear_max {
                continue;
            }
            let tier = EquipTier::from_item_class(item.item_class.max(0) as u8);
            match execute_material_repair_tier(&mut rec.bag, tier, &cfg.economy_cycle) {
                Ok(out) => {
                    item.wear = item.wear_max;
                    repaired += 1;
                    if out.used_kit.is_some() {
                        used_kits += 1;
                    } else {
                        used_raw += 1;
                    }
                }
                Err(e) => {
                    if first_err.is_none() {
                        first_err = Some(e);
                    }
                }
            }
        }
        let _ = self.store.save_player(rec, now_ms);
        if repaired == 0 {
            if let Some(e) = first_err {
                return Err(e);
            }
            return Ok(xlqy3_shared::tr!("全身与背包装备耐久完好，无需维修（0 钱消耗）").into());
        }
        Ok(xlqy3_shared::tr!(
            fmt "一键材料精修完成：修复 {repaired} 件装备（修器包 {used_kits} 次 · 散料回退 {used_raw} 次 · 消耗 0 钱）"
        ))
    }

    pub fn one_click_recycle<R: Rng + ?Sized>(
        &self,
        player: &mut V3PlayerRecord,
        active_pet_name: Option<&str>,
        rng: &mut R,
    ) -> RecycleSummary {
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        self.one_click_recycle_at(player, active_pet_name, now_ms, rng)
    }

    pub fn one_click_recycle_at<R: Rng + ?Sized>(
        &self,
        player: &mut V3PlayerRecord,
        active_pet_name: Option<&str>,
        now_ms: u64,
        rng: &mut R,
    ) -> RecycleSummary {
        let cfg = v3_config::current();
        let recycle_bonus = active_pet_name
            .and_then(|n| active_mythic_passive(n, &cfg.pets_gacha))
            .map(|p| p.recycle_money_bonus_pct)
            .unwrap_or(0);
        let mut summary = player.bag.one_click_recycle(
            &player.filter_rule,
            &cfg.equipment_rules,
            recycle_bonus,
            rng,
        );
        credit_money(&mut player.money, summary.money_gained, cfg.economy.currency.max_balance);
        if summary.divine_shards > 0 {
            let (granted, _) = player.daily_caps.claim(
                now_ms,
                DailyCoreCapKind::DivineShardRecycle,
                summary.divine_shards,
                &cfg.economy_cycle.daily_core_caps,
            );
            summary.divine_shards = granted;
            if granted > 0 {
                player.bag.add_item("神器碎片", 0, granted as u64, false, 0, 0, vec![]);
            }
        }
        if summary.enhance_gem_shards > 0 {
            player.bag.add_item("强化宝石碎片", 0, summary.enhance_gem_shards as u64, false, 0, 0, vec![]);
        }
        summary
    }

    pub fn recycle_single_equip_at<R: Rng + ?Sized>(
        &self,
        player: &mut V3PlayerRecord,
        item_uid: u64,
        active_pet_name: Option<&str>,
        now_ms: u64,
        rng: &mut R,
    ) -> Result<(V3EquipmentItem, RecycleSummary), String> {
        let cfg = v3_config::current();
        let recycle_bonus = active_pet_name
            .and_then(|n| active_mythic_passive(n, &cfg.pets_gacha))
            .map(|p| p.recycle_money_bonus_pct)
            .unwrap_or(0);
        let Some((eq, mut summary)) = player.bag.recycle_equipment_by_uid(
            item_uid,
            &cfg.equipment_rules,
            recycle_bonus,
            rng,
        ) else {
            return Err(xlqy3_shared::tr!("未在装备背包中找到该装备").to_string());
        };
        credit_money(
            &mut player.money,
            summary.money_gained,
            cfg.economy.currency.max_balance,
        );
        if summary.divine_shards > 0 {
            let (granted, _) = player.daily_caps.claim(
                now_ms,
                DailyCoreCapKind::DivineShardRecycle,
                summary.divine_shards,
                &cfg.economy_cycle.daily_core_caps,
            );
            summary.divine_shards = granted;
            if granted > 0 {
                player
                    .bag
                    .add_item("神器碎片", 0, granted as u64, false, 0, 0, vec![]);
            }
        }
        if summary.enhance_gem_shards > 0 {
            player.bag.add_item(
                "强化宝石碎片",
                0,
                summary.enhance_gem_shards as u64,
                false,
                0,
                0,
                vec![],
            );
        }
        Ok((eq, summary))
    }

    pub fn upgrade_equip(
        &self,
        player: &mut V3PlayerRecord,
        item_uid: u64,
    ) -> Result<TierUpgradeReceipt, String> {
        let cfg = v3_config::current();
        let idx = player
            .bag
            .equip_bag
            .iter()
            .position(|e| e.item_uid == item_uid)
            .ok_or_else(|| "未在装备背包中找到该装备".to_string())?;
        let current_tier = player.bag.equip_bag[idx].tier;
        let recipe = cfg
            .equipment_rules
            .tier_upgrades
            .iter()
            .find(|r| r.from == current_tier)
            .ok_or_else(|| "该装备已达最高品阶".to_string())?;
        let avail_mat = player.bag.count_item(&recipe.material_name) as u32;
        let receipt = upgrade_equipment_tier(
            &mut player.bag.equip_bag[idx],
            &cfg.equipment_rules,
            player.money,
            avail_mat,
        )?;
        player.money -= receipt.money_spent;
        player.bag.consume_item(&receipt.material_name, receipt.material_spent as u64);
        Ok(receipt)
    }

    pub fn enchant_equip(
        &self,
        player: &mut V3PlayerRecord,
        item_uid: u64,
        direction_id: &str,
        now_ms: u64,
    ) -> Result<TempEnchantReceipt, String> {
        let cfg = v3_config::current();
        let idx = player
            .bag
            .equip_bag
            .iter()
            .position(|e| e.item_uid == item_uid)
            .ok_or_else(|| "未在装备背包中找到该装备".to_string())?;
        let dir = cfg
            .equipment_rules
            .temporary_enchant
            .directions
            .iter()
            .find(|d| d.id == direction_id)
            .ok_or_else(|| format!("未知附魔方向「{direction_id}」"))?;
        let avail_mob = player.bag.count_item(&dir.mob_material) as u32;
        let avail_gather = player.bag.count_item(&dir.gather_material) as u32;
        let receipt = apply_temp_enchant(
            &mut player.bag.equip_bag[idx],
            direction_id,
            now_ms,
            &cfg.equipment_rules,
            player.money,
            avail_mob,
            avail_gather,
        )?;
        player.money -= receipt.money_spent;
        player.bag.consume_item(&receipt.mob_material, receipt.mob_material_spent as u64);
        player.bag.consume_item(&receipt.gather_material, receipt.gather_material_spent as u64);
        Ok(receipt)
    }

    pub fn gacha_pull<R: Rng + ?Sized>(
        &self,
        player: &mut V3PlayerRecord,
        rng: &mut R,
    ) -> Result<GachaPullOutcome, String> {
        let cfg = v3_config::current();
        let token_name = &cfg.pets_gacha.gacha.token_item_name;
        if !player.bag.consume_item(token_name, 1) {
            return Err(format!("缺少「{token_name}」"));
        }
        let out = pull_beast_token(&player.player_name, &mut player.gacha_pity, &cfg.pets_gacha, rng);
        player.bag.add_item(out.item_name.clone(), 8, out.count as u64, false, 0, 0, vec![]);
        Ok(out)
    }

    pub fn apply_pet_spring(
        &self,
        player: &mut V3PlayerRecord,
        pet_uid: u64,
        now_ms: u64,
    ) -> Result<u64, String> {
        let cfg = v3_config::current();
        let dew = &cfg.pets_gacha.pet_bound_spring.dew_item_name;
        if !player.bag.consume_item(dew, 1) {
            return Err(format!("缺少「{dew}」"));
        }
        let pet = player
            .bag
            .item_bag
            .iter_mut()
            .find(|i| i.item_uid == pet_uid)
            .ok_or_else(|| "未找到目标宠物".to_string())?;
        Ok(apply_pet_bound_spring(pet, now_ms, &cfg.pets_gacha.pet_bound_spring))
    }

    /// 0%-tax traditional stall equipment transfer between two players.
    pub fn buy_stall_equipment(
        &self,
        buyer: &mut V3PlayerRecord,
        seller: &mut V3PlayerRecord,
        item_uid: u64,
        price: u64,
        now_ms: u64,
    ) -> Result<StallTooltipView, String> {
        let cfg = v3_config::current();
        let eq = seller
            .bag
            .equip_bag
            .iter()
            .find(|e| e.item_uid == item_uid)
            .ok_or_else(|| "摊位上未找到该装备".to_string())?
            .clone();
        let tooltip = build_equip_stall_tooltip(&eq, price, now_ms);
        settle_v3_trade(
            &mut buyer.money,
            &mut seller.money,
            price,
            cfg.economy.currency.stall_tax_bps,
            cfg.economy.currency.max_balance,
        )?;
        let transferred = seller.bag.remove_equipment_by_uid(item_uid).unwrap();
        buyer.bag.add_equipment(transferred);
        Ok(tooltip)
    }

    pub fn claim_daily(
        &self,
        player: &mut V3PlayerRecord,
        quest_id: &str,
    ) -> Result<QuestClaimReceipt, String> {
        let cfg = v3_config::current();
        let q = cfg
            .dungeons_dailies
            .dailies
            .iter()
            .chain(cfg.dungeons_dailies.weeklies.iter())
            .find(|q| q.id == quest_id)
            .ok_or_else(|| format!("未找到任务 {quest_id}"))?;
        let receipt = claim_v3_quest(q, &mut player.bag, &mut player.money, cfg.economy.currency.max_balance)?;
        player.titles.progress.daily_quests_completed = player
            .titles
            .progress
            .daily_quests_completed
            .saturating_add(1);
        if player.titles.progress.daily_quests_completed >= 10 {
            let now_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            let _ = unlock_title(&mut player.titles, &cfg.titles, "daily_artisan_10", now_ms);
        }
        Ok(receipt)
    }

    /// Idempotent weekly Sunday 24:00 通天塔 Ranking settlement.
    /// Grants 7-day competitive ranking titles (`通天剑圣` / `凌霄尊者` / `摘星问道`)
    /// directly to ranked players' persistent `V3PlayerRecord`s.
    pub fn settle_tower_week(
        &mut self,
        week_key: &str,
        now_ms: u64,
    ) -> Result<Vec<TowerSettlementMail>, String> {
        let cfg = v3_config::current();
        let entries: Vec<TowerRankingEntry> = self.store.load_tower_week(week_key)?;
        let mails = settle_weekly_tower_ranking(entries, &cfg.dungeons_dailies);
        if !self.store.mark_week_settled(week_key, now_ms, mails.len())? {
            return Ok(Vec::new());
        }
        for mail in &mails {
            let title_id = match mail.rank {
                1 => Some("tower_weekly_rank1"),
                2..=3 => Some("tower_weekly_top3"),
                4..=10 => Some("tower_weekly_top10"),
                _ => None,
            };
            if let Some(tid) = title_id {
                let snapshot = {
                    let rec = self.ensure_record_by_name(&mail.recipient);
                    let _ = unlock_title(&mut rec.titles, &cfg.titles, tid, now_ms);
                    rec.clone()
                };
                let _ = self.store.save_player(&snapshot, now_ms);
            }
        }
        Ok(mails)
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
    let (phys_atk, mag_atk, phys_def, mag_def, life_max, acc, dodge, elem_atk, elem_def, crit_bonus) =
        if let Some(eff) = effective {
            (
                eff.attack.physical,
                eff.attack.magical,
                eff.defence.physical,
                eff.defence.magical,
                eff.life_max,
                eff.accuracy,
                eff.dodge,
                eff.attack.fire
                    + eff.attack.lightning
                    + eff.attack.ice
                    + eff.attack.poison,
                eff.defence.fire
                    + eff.defence.lightning
                    + eff.defence.ice
                    + eff.defence.poison,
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
    let mut lifesteal_pct = 0.0_f64;
    let mut dmg_reduce_pct = 0.0_f64;
    let mut boss_dmg_pct = 0.0_f64;

    for (slot_idx, slot) in player.inventory.equip.iter().enumerate() {
        let Some(item) = slot else { continue };
        for line in &item.v3_innate_affixes {
            if line.contains('★') {
                gold_affix_count += 1;
            }
        }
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
            if let Some(passive) = active_mythic_passive(&item.name, &cfg.pets_gacha) {
                p_base = p_base.saturating_add(10_000);
                lifesteal_pct += f64::from(passive.lifesteal_pct.max(0));
                dmg_reduce_pct += f64::from(passive.damage_reduce_pct.max(0));
                boss_dmg_pct += f64::from(passive.boss_damage_pct.max(0));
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
mod tests {
    use super::*;
    use rand::rngs::SmallRng;
    use rand::SeedableRng;
    use xlqy3_shared::v3::config::EquipTier;
    use xlqy3_shared::v3::dynamic_rates::SoftPityState;
    use xlqy3_shared::v3::equipment::{EquipFilterRule, V3Affix, V3EquipmentItem};
    use xlqy3_shared::v3::pets_gacha::GachaPityState;

    fn fresh_player(name: &str, money: u64) -> V3PlayerRecord {
        V3PlayerRecord {
            player_name: name.into(),
            money,
            bag: V3InfiniteBag::default(),
            filter_rule: EquipFilterRule::default(),
            soft_pity: SoftPityState::default(),
            gacha_pity: GachaPityState::default(),
            titles: PlayerTitleState::default(),
            daily_caps: DailyCoreCapTracker::default(),
        }
    }

    #[test]
    fn full_v3_service_end_to_end_lifecycle_snapshot() {
        let store = V3SqliteStore::open_in_memory().unwrap();
        let mut svc = V3RuntimeService::new(store);
        let mut rng = SmallRng::seed_from_u64(3030);
        let sat_ms = 1_780_729_200_000_u64;

        // 1. Server tick spawns Luck Tide + all World Bosses with clickable coords.
        let broadcasts = svc.tick(sat_ms, &mut rng);
        assert!(broadcasts.len() >= 6);
        assert!(broadcasts[0].contains("【灵气潮汐】"));

        // 2. Two players contest 武当魔尊: individual highest damage wins (齐天大圣 +15%).
        let dmg_a = svc.record_boss_damage("boss_wudang", "剑客甲", 100_000, Some("齐天大圣")).unwrap();
        assert_eq!(dmg_a, 115_000);
        svc.record_boss_damage("boss_wudang", "道长乙", 110_000, None).unwrap();
        let BossKillOutcome::Fixed { owner, loot } = svc.finish_boss_kill("boss_wudang", sat_ms, &mut rng).unwrap() else {
            panic!("expected fixed boss outcome");
        };
        assert_eq!(owner, "剑客甲");
        assert!(loot.equipment.iter().any(|e| e.tier == EquipTier::Divine));

        // 3. Player upgrades a gold Immortal item to Divine with 神器碎片 ×15, enchants 24h, sells 0% tax.
        let mut seller = fresh_player("剑客甲", 5_000_000);
        let mut buyer = fresh_player("富商丙", 500_000_000);
        let uid = seller.bag.add_equipment(V3EquipmentItem {
            item_uid: 0,
            name: "天雷神胚剑".into(),
            slot_kind: 7,
            tier: EquipTier::Immortal,
            level: 80,
            enhance_stars: 0,
            identified: true,
            affixes: vec![V3Affix {
                id: "lifesteal".into(),
                label: "攻击吸血".into(),
                value: 6,
                unit: "%".into(),
                is_gold: true,
            }],
            temp_enchant: None,
        });
        seller.bag.add_item("神器碎片", 0, 15, false, 0, 0, vec![]);
        let up = svc.upgrade_equip(&mut seller, uid).unwrap();
        assert_eq!(up.to, EquipTier::Divine);

        seller.bag.add_item("妖骨", 0, 160, false, 0, 0, vec![]);
        seller.bag.add_item("一级矿藏", 0, 100, false, 0, 0, vec![]);
        svc.enchant_equip(&mut seller, uid, "breaker", sat_ms).unwrap();

        let tooltip = svc.buy_stall_equipment(&mut buyer, &mut seller, uid, 150_000_000, sat_ms + 3_600_000).unwrap();
        assert_eq!(tooltip.price_zh, "1亿5000万");
        assert_eq!(tooltip.enchant_remaining_secs, Some(82_800));
        assert_eq!(buyer.bag.equip_bag.len(), 1);
        assert_eq!(seller.bag.equip_bag.len(), 0);

        // 4. Weekly 通天塔 settlement is idempotent.
        svc.store.record_tower_entry("2026-W51", &TowerRankingEntry {
            player_name: "剑客甲".into(),
            profession: "道".into(),
            highest_floor: 30,
            clear_time_ms: 75_000,
        }).unwrap();
        let mails = svc.settle_tower_week("2026-W51", sat_ms + 86_400_000).unwrap();
        assert_eq!(mails.len(), 1);
        assert_eq!(mails[0].rank, 1);
        assert_eq!(mails[0].title.as_deref(), Some("通天至尊"));
        assert!(svc.settle_tower_week("2026-W51", sat_ms + 86_400_000).unwrap().is_empty());
    }

    #[test]
    fn live_session_actions_kill_drop_upgrade_enchant_gacha_and_recycle() {
        let store = V3SqliteStore::open_in_memory().unwrap();
        let mut svc = V3RuntimeService::new(store);
        let mut rng = SmallRng::seed_from_u64(20261218);
        let now_ms = 1_767_268_800_000; // 2026-01-01 12:00 UTC

        let mut player = PlayerState {
            name: "实测剑仙".into(),
            level: 60,
            gold: 2_000_000,
            profession: xlqy3_shared::models::Profession::Taoist,
            ..PlayerState::default()
        };
        svc.ensure_player_record(&player);

        // Relax filter so live monster kills keep dropped gear into equip_bag.
        let (st_f, _) = svc.handle_session_action(
            &mut player,
            now_ms,
            V3ActionKind::UpdateEquipFilter,
            "",
            0,
            1,
            0,
            0,
            &mut rng,
        );
        assert!(st_f.ok && st_f.filter_min_tier == 1);

        // Live monster kills in 华中 drop auto-identified equipment into infinite bag.
        let mut dropped_uid = 0u64;
        for _ in 0..80 {
            let (_notice, st) = svc.on_live_monster_kill(&mut player, "武当山", "武当妖道", now_ms, &mut rng);
            if let Some(eq) = st.equips.first() {
                dropped_uid = eq.item_uid;
                break;
            }
        }
        assert!(dropped_uid > 0, "expected live monster kill in 武当山 to drop auto-identified gear");

        // Seed upgrade & 24h enchant materials + 天兽令 into live v3 player bag.
        {
            let rec = svc.players.get_mut("实测剑仙").unwrap();
            rec.bag.add_item("升级宝石", 1, 50, false, 0, 0, vec![]);
            rec.bag.add_item("神器碎片", 1, 20, false, 0, 0, vec![]);
            rec.bag.add_item("妖骨", 1, 200, false, 0, 0, vec![]);
            rec.bag.add_item("一级矿藏", 1, 200, false, 0, 0, vec![]);
            rec.bag.add_item("天兽令", 2, 2, false, 0, 0, vec![]);
        }

        // TierUpgrade via live session action preserves affixes and raises tier.
        let (st_up, _) = svc.handle_session_action(
            &mut player,
            now_ms,
            V3ActionKind::TierUpgrade,
            "",
            dropped_uid,
            0,
            0,
            0,
            &mut rng,
        );
        assert!(st_up.ok, "TierUpgrade failed: {}", st_up.message);

        // TempEnchant24h via live session action attaches a 24h non-stackable enchant.
        let (st_enc, _) = svc.handle_session_action(
            &mut player,
            now_ms,
            V3ActionKind::TempEnchant24h,
            "breaker",
            dropped_uid,
            0,
            0,
            0,
            &mut rng,
        );
        assert!(st_enc.ok, "TempEnchant24h failed: {}", st_enc.message);
        assert!(st_enc
            .equips
            .iter()
            .any(|e| e.item_uid == dropped_uid && e.enchant_remaining_secs > 80_000));

        // GachaPull via live session action consumes 1 天兽令 and advances pity or grants reward.
        let (st_gacha, _) = svc.handle_session_action(
            &mut player,
            now_ms,
            V3ActionKind::GachaPull,
            "",
            0,
            0,
            0,
            0,
            &mut rng,
        );
        assert!(st_gacha.ok, "GachaPull failed: {}", st_gacha.message);
        assert_eq!(st_gacha.token_count, 1);
        assert_eq!(st_gacha.gacha_pull_seq, 1);
        assert_eq!(st_gacha.gacha_batch_results.len(), 1);
        assert!(!st_gacha.last_gacha_reward.is_empty());

        // GachaPull10 atomically refuses when fewer than 10 tokens remain without consuming any.
        let (st_ten_fail, _) = svc.handle_session_action(
            &mut player,
            now_ms,
            V3ActionKind::GachaPull10,
            "",
            0,
            0,
            0,
            0,
            &mut rng,
        );
        assert!(!st_ten_fail.ok);
        assert_eq!(st_ten_fail.token_count, 1);
        assert_eq!(st_ten_fail.gacha_pull_seq, 1);

        // Grant 10 tokens and push mythic_pity to 115 -> GachaPull10 guarantees a Mythic hit!
        if let Some(rec) = svc.players.get_mut(&player.name) {
            rec.bag.add_item("天兽令", 2, 10, false, 0, 0, vec![]);
            rec.gacha_pity.mythic_pity = 115;
        }
        let (st_ten_ok, _) = svc.handle_session_action(
            &mut player,
            now_ms,
            V3ActionKind::GachaPull10,
            "",
            0,
            0,
            0,
            0,
            &mut rng,
        );
        assert!(st_ten_ok.ok, "GachaPull10 failed: {}", st_ten_ok.message);
        assert_eq!(st_ten_ok.token_count, 1);
        assert_eq!(st_ten_ok.gacha_pull_seq, 2);
        assert_eq!(st_ten_ok.gacha_batch_results.len(), 10);
        assert!(
            st_ten_ok.gacha_batch_results.iter().any(|o| o.tier == 2),
            "10-pull crossing 120 pity must guarantee at least one Mythic pet"
        );

        // Tighten filter to Divine-only and OneClickRecycle clears lower-tier gear for 钱 + 元神.
        let _ = svc.handle_session_action(
            &mut player,
            now_ms,
            V3ActionKind::UpdateEquipFilter,
            "",
            0,
            5,
            3,
            2,
            &mut rng,
        );
        let gold_before_recycle = player.gold;
        let (st_rec, _) = svc.handle_session_action(
            &mut player,
            now_ms,
            V3ActionKind::OneClickRecycle,
            "",
            0,
            0,
            0,
            0,
            &mut rng,
        );
        assert!(st_rec.ok, "OneClickRecycle failed: {}", st_rec.message);
        assert!(player.gold >= gold_before_recycle);
    }

    #[test]
    fn simultaneous_rare_world_boss_wave_spawns_all_five_maps_together() {
        let store = V3SqliteStore::open_in_memory().unwrap();
        let mut svc = V3RuntimeService::new(store);
        let mut rng = SmallRng::seed_from_u64(2026);
        let t0 = 1_760_000_000_000_u64;

        // Wave 1: all 5 rare bosses spawn simultaneously across 仙霞岭/武夷山/雁荡山/巫山/桐柏山.
        let broadcasts = svc.tick(t0, &mut rng);
        assert!(broadcasts.iter().any(|b| b.contains("5 只稀有大Boss已同时降临")));
        for (id, expected_map) in [
            ("world_boss_xianxia", "仙霞岭"),
            ("world_boss_wuyi", "武夷山"),
            ("world_boss_yandang", "雁荡山"),
            ("world_boss_wushan", "巫山"),
            ("world_boss_tongbai", "桐柏山"),
        ] {
            let b = svc.bosses.get(id).expect("rare boss spawned");
            assert!(b.alive && b.is_rare && b.map_name == expected_map);
        }

        // Kill 2 bosses at staggered timestamps; neither should respawn before the shared wave.
        svc.record_boss_damage("world_boss_xianxia", "甲", 50_000, None).unwrap();
        svc.finish_boss_kill("world_boss_xianxia", t0 + 60_000, &mut rng).unwrap();
        svc.record_boss_damage("world_boss_wushan", "乙", 80_000, None).unwrap();
        svc.finish_boss_kill("world_boss_wushan", t0 + 600_000, &mut rng).unwrap();

        let _ = svc.tick(t0 + 3_600_000, &mut rng);
        assert!(!svc.bosses["world_boss_xianxia"].alive);
        assert!(!svc.bosses["world_boss_wushan"].alive);

        // Next shared wave: both respawn simultaneously in the exact same tick!
        let next_wave = svc.next_rare_wave_ms.unwrap();
        let wave2 = svc.tick(next_wave, &mut rng);
        assert!(svc.bosses["world_boss_xianxia"].alive);
        assert!(svc.bosses["world_boss_wushan"].alive);
        assert!(wave2.iter().any(|b| b.contains("仙霞岭")));
        assert!(wave2.iter().any(|b| b.contains("巫山")));
    }

    #[test]
    fn title_bonuses_boost_effective_stats_speed_and_observer_npc_view() {
        let store = V3SqliteStore::open_in_memory().unwrap();
        let mut svc = V3RuntimeService::new(store);
        let skills = crate::skills::SkillCatalogue::default();
        let t0 = 1_780_729_200_000_u64;

        let mut player = PlayerState {
            name: "图鉴剑仙".into(),
            level: 80,
            phys_atk: 1_000,
            magic_atk: 1_000,
            phys_def: 500,
            magic_def: 500,
            life_max: 10_000,
            life: 10_000,
            speed: 5,
            ..PlayerState::default()
        };
        let base = crate::effects::effective_player_stats(&player, &skills);
        assert_eq!(base.attack.physical, 1_000);
        assert_eq!(crate::effects::effective_player_speed(&player), 5);

        let cfg = v3_config::current();
        for def in &cfg.titles.titles {
            let _ = svc.unlock_player_title(&mut player, &def.id, t0);
        }
        let boosted = crate::effects::effective_player_stats(&player, &skills);
        assert!(boosted.attack.physical > 1_100, "capped +12% + flat atk boost");
        assert!(boosted.defence.physical > 550, "capped +12% + flat def boost");
        assert!(boosted.life_max > 11_500, "capped +12% + flat HP boost");
        assert_eq!(crate::effects::effective_player_speed(&player), 6);

        let mut rng = SmallRng::seed_from_u64(77);
        let _ = svc.handle_session_action(
            &mut player,
            t0,
            V3ActionKind::EquipTitle,
            "tower_weekly_rank1",
            0,
            0,
            0,
            0,
            &mut rng,
        );
        let view = crate::world::player_view_with(&player, &skills, None);
        assert_eq!(view.active_title, "通天剑圣");
        assert_eq!(view.active_title_tier, 4);
    }

    #[test]
    fn v3_end_to_end_vending_transfers_enchanted_equip_and_infinite_stack_at_zero_tax() {
        let data = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let catalogue = crate::items::ItemCatalogue::load(&data).expect("catalogue");
        let store = V3SqliteStore::open_in_memory().unwrap();
        let mut svc = V3RuntimeService::new(store);
        let t0 = 1_780_729_200_000_u64;

        let mut seller = PlayerState {
            name: "摆摊剑仙".into(),
            level: 60,
            map: "杭州城".into(),
            x: 1000,
            y: 1000,
            gold: 1_000_000,
            ..PlayerState::default()
        };
        let mut buyer = PlayerState {
            name: "淘宝道友".into(),
            level: 60,
            map: "杭州城".into(),
            x: 1020,
            y: 1000,
            gold: 200_000_000,
            ..PlayerState::default()
        };

        // Seed seller's V3 infinite bag with an enchanted god-roll 神器 + tradable 升级宝石
        svc.ensure_player_record(&seller);
        let equip_uid = {
            let rec = svc.players.get_mut(&seller.name).unwrap();
            rec.bag.add_item("升级宝石", 9, 20, false, 0, 0, vec![]);
            rec.bag.add_equipment(xlqy3_shared::v3::equipment::V3EquipmentItem {
                item_uid: 99_001,
                name: "青锋剑".into(),
                slot_kind: 6,
                tier: EquipTier::Divine,
                level: 60,
                enhance_stars: 9,
                identified: true,
                affixes: vec![
                    xlqy3_shared::v3::equipment::V3Affix {
                        id: "attack_pct".into(),
                        label: "攻击百分比".into(),
                        value: 12,
                        unit: "%".into(),
                        is_gold: true,
                    },
                    xlqy3_shared::v3::equipment::V3Affix {
                        id: "crit_rate".into(),
                        label: "暴击率".into(),
                        value: 9,
                        unit: "%".into(),
                        is_gold: true,
                    },
                ],
                temp_enchant: Some(xlqy3_shared::v3::equipment::V3TempEnchant {
                    direction_id: "breaker".into(),
                    label: "破军（攻/暴）".into(),
                    value: 16,
                    unit: "%".into(),
                    expires_at_ms: t0 + 86_400_000,
                }),
            })
        };

        // 1. Seller lists the enchanted 神器 + 升级宝石×10 from V3 Infinite Bag onto Stall
        let (st_eq, changed_eq) = svc.handle_stall_list_action(
            &mut seller,
            &catalogue,
            t0,
            V3ActionKind::ListEquipToStall,
            "",
            equip_uid,
        );
        assert!(st_eq.ok && changed_eq, "list equip: {}", st_eq.message);
        let (st_gem, changed_gem) = svc.handle_stall_list_action(
            &mut seller,
            &catalogue,
            t0,
            V3ActionKind::ListStackToStall,
            "升级宝石",
            10,
        );
        assert!(st_gem.ok && changed_gem, "list gem: {}", st_gem.message);
        assert!(seller.inventory.sale[0].is_some());
        assert!(seller.inventory.sale[1].is_some());
        let listed_eq = seller.inventory.sale[0].as_ref().unwrap();
        assert_eq!(listed_eq.item_uid, equip_uid);
        assert_eq!(listed_eq.v3_innate_affixes.len(), 2);
        assert!(listed_eq.v3_innate_affixes[0].contains("★ 天生：攻击百分比 +12%"));
        assert!(listed_eq.v3_enchant_label.contains("破军"));
        assert_eq!(listed_eq.v3_enchant_remaining_secs, 86_400);

        // 2. Price both items & open stall
        crate::vending::set_price(&mut seller, 0, 150_000_000, &catalogue).unwrap();
        crate::vending::set_price(&mut seller, 1, 50_000, &catalogue).unwrap();
        crate::vending::set_advertisement(&mut seller, "极品神兵零税甩卖").unwrap();
        crate::vending::start(&mut seller, crate::vending::StartProximity::default(), 20_000)
            .unwrap();

        // 3. One hour later, buyer views stall and sees live ticking 23h enchant countdown
        let t1 = t0 + 3_600_000;
        let mut visible = crate::vending::listings(&seller, &catalogue, 20_000).unwrap();
        for l in &mut visible {
            V3RuntimeService::refresh_slot_v3_timers(&mut l.item, t1);
        }
        assert_eq!(visible.len(), 2);
        assert_eq!(visible[0].item.v3_enchant_remaining_secs, 82_800);

        // 4. Buyer buys the enchanted 神器 at 1.5亿钱 (0% tax) -> transfers into buyer's V3 equip_bag
        let outcome = crate::vending::purchase(
            &mut buyer,
            &mut seller,
            0,
            1,
            150_000_000,
            &catalogue,
            20_000,
        )
        .unwrap();
        assert_eq!(outcome.purchased_item_uid, equip_uid);
        assert!(svc.complete_stalled_equip_sale(&mut buyer, &mut seller, outcome.purchased_item_uid, t1));
        assert_eq!(seller.gold, 151_000_000, "0% tax full credit to seller");
        assert_eq!(buyer.gold, 50_000_000);
        assert!(
            buyer.inventory.bag.iter().flatten().all(|s| s.item_uid != equip_uid),
            "proxy native slot removed from buyer bag"
        );
        let buyer_rec = svc.players.get(&buyer.name).unwrap();
        assert_eq!(buyer_rec.bag.equip_bag.len(), 1);
        let transferred = &buyer_rec.bag.equip_bag[0];
        assert_eq!(transferred.tier, EquipTier::Divine);
        assert_eq!(transferred.affixes.len(), 2);
        assert_eq!(
            transferred.temp_enchant.as_ref().unwrap().remaining_seconds(t1),
            82_800,
            "24h enchant ticks continuously across stall trade"
        );

        // 5. Buyer buys 5× 升级宝石 at 5万/个 (0% tax)
        let gem_out = crate::vending::purchase(
            &mut buyer,
            &mut seller,
            1,
            5,
            50_000,
            &catalogue,
            20_000,
        )
        .unwrap();
        assert_eq!(gem_out.total_price, 250_000);
        assert_eq!(seller.gold, 151_250_000);
    }

    #[test]
    fn real_world_map_spawns_scale_strictly_by_tier_and_preserve_friendly_npcs() {
        let data_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        crate::v3_config::init_global(data_dir.join("v3")).expect("v3 config");
        let templates: std::collections::HashMap<
            String,
            std::sync::Arc<xlqy3_shared::models::NpcTemplate>,
        > = crate::world::load_npc_templates(&data_dir)
            .expect("npc templates")
            .into_iter()
            .map(|(k, v)| (k, std::sync::Arc::new(v)))
            .collect();
        let catalogue =
            crate::world::SourceMapNpcCatalogue::load(&data_dir).expect("map npc catalogue");
        let passability = crate::passability::PassabilityMap::load(&data_dir);
        let mut rng = rand::rngs::SmallRng::seed_from_u64(42);

        let chain = ["桐柏山", "巫山", "武当山", "衡山山洞", "桐柏山秘道二层", "万邪岭"];
        let mut prev_avg_hp = 0_i64;
        let mut prev_avg_atk = 0_i64;

        for map_name in chain {
            let mut instances = catalogue
                .instantiate_map(map_name, &templates, &passability, false, &mut rng)
                .unwrap_or_else(|e| panic!("instantiate {map_name}: {e}"));
            let before_friendlies: Vec<(String, i32)> = instances
                .iter()
                .filter(|n| n.entity_kind != xlqy3_shared::models::EntityKind::Enemy)
                .map(|n| (n.id.clone(), n.template.life_max))
                .collect();

            crate::world::World::apply_v3_map_difficulty_scaling(map_name, &mut instances);

            // Friendly NPCs / TaskObjects remain completely untouched.
            for (fid, old_hp) in &before_friendlies {
                let after = instances.iter().find(|n| &n.id == fid).unwrap();
                assert_eq!(after.template.life_max, *old_hp, "friendly {fid} altered on {map_name}");
            }

            let normal_mobs: Vec<_> = instances
                .iter()
                .filter(|n| {
                    n.entity_kind == xlqy3_shared::models::EntityKind::Enemy
                        && n.template.source_class == 0
                        && n.template.life_max > 10
                })
                .collect();
            assert!(!normal_mobs.is_empty(), "{map_name} should have hostile normal mobs");
            let avg_hp =
                normal_mobs.iter().map(|n| i64::from(n.template.life_max)).sum::<i64>()
                    / (normal_mobs.len() as i64);
            let avg_atk =
                normal_mobs.iter().map(|n| i64::from(n.template.phys_atk.max(n.template.magic_atk))).sum::<i64>()
                    / (normal_mobs.len() as i64);

            // 桐柏山秘道二层 is in same 中4 tier as 衡山山洞 (~580k HP / ~48k ATK); every other step strictly rises!
            if map_name == "桐柏山秘道二层" {
                assert!(avg_hp >= 500_000, "桐柏山秘道二层 avg_hp={avg_hp} should be ~580k");
                assert!(avg_atk >= 42_000, "桐柏山秘道二层 avg_atk={avg_atk} should be ~48k");
            } else {
                assert!(
                    avg_hp > prev_avg_hp,
                    "{map_name} avg_hp={avg_hp} must strictly exceed previous tier {prev_avg_hp}"
                );
                assert!(
                    avg_atk > prev_avg_atk,
                    "{map_name} avg_atk={avg_atk} must strictly exceed previous tier {prev_avg_atk}"
                );
                prev_avg_hp = avg_hp;
                prev_avg_atk = avg_atk;
            }
        }

        // Verify live underpower pressure hook on starter player in 万邪岭 vs 杭州城
        let mut starter = PlayerState::default();
        starter.name = "战力校验".into();
        starter.level = 70;
        starter.map = "万邪岭".into();
        let effective = crate::effects::EffectivePlayerStats {
            attack: xlqy3_shared::formulas::DamageChannels {
                physical: 1_500,
                magical: 1_500,
                ..Default::default()
            },
            defence: xlqy3_shared::formulas::DamageChannels {
                physical: 1_200,
                magical: 1_200,
                ..Default::default()
            },
            accuracy: 600,
            dodge: 350,
            life_max: 6_000,
            thew_max: 1_000,
            mana_max: 1_000,
            dander_max: 100,
            critical_bonus: 0,
            attack_element: xlqy3_shared::wu_xing::WuXing::None,
            defend_element: xlqy3_shared::wu_xing::WuXing::None,
        };
        let (out_abyss, in_abyss) = crate::v3_service::map_underpower_multipliers(&starter, effective);
        assert!(out_abyss < 0.35, "starter outgoing in 万邪岭 must be crushed: {out_abyss}");
        assert!(in_abyss > 2.2, "starter incoming in 万邪岭 must spike: {in_abyss}");

        starter.map = "杭州城".into();
        assert_eq!(crate::v3_service::map_underpower_multipliers(&starter, effective), (1.0, 1.0));
    }

    #[test]
    fn p0_batch1_exploits_blocked_tower_boss_gem_single_copy_and_stalled_proxy_guard() {
        let store = V3SqliteStore::open_in_memory().unwrap();
        let mut svc = V3RuntimeService::new(store);
        let mut rng = rand::rngs::StdRng::seed_from_u64(42);
        let now_ms = 1_760_000_000_000_u64;

        // P0-1: Direct TowerChallenge action never mints gold/shards/ranking.
        let mut hero = PlayerState {
            name: "反刷测试".into(),
            gold: 100_000,
            ..PlayerState::default()
        };
        let (st, _) = svc.handle_session_action(
            &mut hero,
            now_ms,
            V3ActionKind::TowerChallenge,
            "",
            0,
            0,
            0,
            0,
            &mut rng,
        );
        assert!(!st.ok, "direct TowerChallenge must be refused");
        assert_eq!(hero.gold, 100_000, "direct TowerChallenge must not grant gold");
        assert!(st.tower_ranks.is_empty(), "direct TowerChallenge must not forge rank");
        assert_eq!(svc.ensure_player_record(&hero).bag.count_item("神器碎片"), 0);

        // Authoritative clear grants floor 1 reward ONCE; re-clearing floor 1 grants 0 extra.
        let msg1 = svc.record_authoritative_tower_floor_clear(&mut hero, 1, 45_000, now_ms);
        assert!(msg1.contains("首通"));
        assert_eq!(hero.gold, 115_000);
        assert_eq!(svc.ensure_player_record(&hero).bag.count_item("神器碎片"), 1);
        let msg2 = svc.record_authoritative_tower_floor_clear(&mut hero, 1, 30_000, now_ms + 1_000);
        assert!(!msg2.contains("首通"));
        assert_eq!(hero.gold, 115_000, "re-clearing same floor must not mint extra gold");
        assert_eq!(svc.ensure_player_record(&hero).bag.count_item("神器碎片"), 1);

        // P0-2: Native bag catalyst is atomically absorbed (zero duplication).
        let mut cat = xlqy3_shared::models::ItemSlot::default();
        cat.name = "滤鼎催化液".into();
        cat.quantity = 3;
        hero.inventory.bag[0] = Some(cat);
        let moved = {
            let rec = svc.ensure_player_record(&hero);
            V3RuntimeService::absorb_legacy_bag_item(&mut hero, rec, "滤鼎催化液")
        };
        assert_eq!(moved, 3);
        assert!(hero.inventory.bag[0].is_none(), "native bag slot must be emptied when moved");
        assert_eq!(svc.ensure_player_record(&hero).bag.count_item("滤鼎催化液"), 3);

        // P0-4: Fixed & Rare World Bosses award 强化宝石, NEVER retired 免死金牌.
        let _ = svc.tick(now_ms, &mut rng);
        let fixed_id = svc
            .bosses
            .values()
            .find(|b| !b.is_rare && b.alive)
            .map(|b| b.boss_id.clone())
            .expect("alive fixed boss");
        let (owner, notice) = svc
            .settle_live_world_boss_kill(
                &fixed_id,
                "镇山妖王",
                &[("屠龙勇者".into(), 999_999, None)],
                now_ms + 5_000,
                &mut rng,
            )
            .expect("fixed boss kill");
        assert_eq!(owner, "屠龙勇者");
        assert!(!notice.contains("免死金牌"), "boss drop must never mention 免死金牌: {notice}");
        let winner_rec = svc.players.get("屠龙勇者").unwrap();
        assert_eq!(winner_rec.bag.count_item("免死金牌"), 0);
        assert!(winner_rec.bag.count_item("强化宝石") > 0, "fixed boss must grant 强化宝石");

        // P0-5: Legacy 2.0 recycler refuses any V3 equip proxy (`item_uid != 0`).
        let mut proxy = xlqy3_shared::models::ItemSlot::default();
        proxy.name = "青锋剑".into();
        proxy.kind = 1;
        proxy.item_class = 4;
        proxy.item_uid = 10_001;
        assert!(!crate::equipment_progression::recycle::is_recyclable(&proxy, 20261220));
    }

    #[test]
    fn p0_batch2_teleport_guards_uid_collision_immunity_and_atomic_vending_v3_commit() {
        let store = V3SqliteStore::open_in_memory().unwrap();
        let mut svc = V3RuntimeService::new(store);
        let mut rng = rand::rngs::StdRng::seed_from_u64(99);
        let now_ms = 1_760_000_000_000_u64;

        // P0-10: Dead or vending players cannot use SecretRealmTravel / LandScrollTravel, 0 fee spent.
        let mut dead_hero = PlayerState {
            name: "倒地侠客".into(),
            gold: 5_000_000,
            dead: true,
            life: 0,
            ..PlayerState::default()
        };
        let (st_dead, tp_dead) = svc.handle_session_action(
            &mut dead_hero,
            now_ms,
            V3ActionKind::SecretRealmTravel,
            "ling_shou_gu",
            0,
            0,
            0,
            0,
            &mut rng,
        );
        assert!(!st_dead.ok && tp_dead.is_none());
        assert_eq!(dead_hero.gold, 5_000_000, "dead player must not be charged scroll fee");

        let mut vendor = PlayerState {
            name: "摆摊商贩".into(),
            gold: 5_000_000,
            life: 1_000,
            on_sale: true,
            ..PlayerState::default()
        };
        let (st_sale, tp_sale) = svc.handle_session_action(
            &mut vendor,
            now_ms,
            V3ActionKind::LandScrollTravel,
            "仙霞岭",
            0,
            0,
            0,
            0,
            &mut rng,
        );
        assert!(!st_sale.ok && tp_sale.is_none());

        // P0-11: `V3InfiniteBag::add_equipment` never overwrites or collides with `stalled_equips`.
        let mut bag = V3InfiniteBag::default();
        let eq1 = V3EquipmentItem {
            item_uid: 10_001,
            name: "原版神器甲".into(),
            slot_kind: 2,
            tier: EquipTier::Divine,
            level: 70,
            identified: true,
            affixes: vec![],
            enhance_stars: 0,
            temp_enchant: None,
        };
        bag.stalled_equips.insert(10_001, eq1);
        let eq2 = V3EquipmentItem {
            item_uid: 10_001, // simulated restart collision!
            name: "新掉神器剑".into(),
            slot_kind: 0,
            tier: EquipTier::Divine,
            level: 70,
            identified: true,
            affixes: vec![],
            enhance_stars: 0,
            temp_enchant: None,
        };
        let assigned = bag.add_equipment(eq2);
        assert!(assigned > 10_001, "colliding UID must be reassigned past stalled_equips max: {assigned}");
        assert!(bag.stalled_equips.contains_key(&10_001));

        // P0-7: `plan_stalled_equip_sale` strips buyer proxy BEFORE SQLite commit & allocates fresh buyer UID.
        let mut seller = PlayerState {
            name: "原子卖家".into(),
            gold: 1_000_000,
            ..PlayerState::default()
        };
        let mut buyer = PlayerState {
            name: "原子买家".into(),
            gold: 2_000_000,
            ..PlayerState::default()
        };
        {
            let srec = svc.ensure_player_record(&seller);
            srec.bag.stalled_equips.insert(
                42,
                V3EquipmentItem {
                    item_uid: 42,
                    name: "神兵利器".into(),
                    slot_kind: 0,
                    tier: EquipTier::Divine,
                    level: 70,
                    identified: true,
                    affixes: vec![],
                    enhance_stars: 5,
                    temp_enchant: None,
                },
            );
            let brec = svc.ensure_player_record(&buyer);
            brec.bag.stalled_equips.insert(
                42,
                V3EquipmentItem {
                    item_uid: 42,
                    name: "买家自有摊位神器".into(),
                    slot_kind: 1,
                    tier: EquipTier::Divine,
                    level: 70,
                    identified: true,
                    affixes: vec![],
                    enhance_stars: 3,
                    temp_enchant: None,
                },
            );
        }
        let mut proxy_slot = xlqy3_shared::models::ItemSlot::default();
        proxy_slot.name = "神兵利器".into();
        proxy_slot.item_uid = 42;
        buyer.inventory.bag[0] = Some(proxy_slot);
        let (buyer_v3, seller_v3) = svc
            .plan_stalled_equip_sale(&mut buyer, &seller, 42)
            .expect("planned atomic sale");
        assert!(buyer.inventory.bag[0].is_none(), "proxy must be stripped BEFORE sqlite commit");
        assert!(!seller_v3.bag.stalled_equips.contains_key(&42));
        assert!(buyer_v3.bag.stalled_equips.contains_key(&42), "buyer's own stalled equip must stay intact");
        assert_eq!(buyer_v3.bag.equip_bag.len(), 1);
        assert_ne!(buyer_v3.bag.equip_bag[0].item_uid, 42, "buyer must get fresh non-colliding UID");
        let _ = &mut seller;
    }

    #[test]
    fn money_repair_deducts_tiered_gold_and_composable_filter_persists_over_wire() {
        let mut svc = V3RuntimeService::new(V3SqliteStore::open_in_memory().unwrap());
        let mut rng = SmallRng::seed_from_u64(303);
        let now_ms = 1_780_466_400_000_u64;
        let mut player = PlayerState {
            name: "修理测试号".into(),
            gold: 200_000,
            ..PlayerState::default()
        };
        // Equip a half-damaged Spirit (法器) weapon (full=6000 -> half=3000) and a half-damaged Divine (神器) armor (full=150000 -> half=75000)
        player.inventory.equip[7] = Some(xlqy3_shared::models::ItemSlot {
            name: "幽冥剑".into(),
            kind: 6,
            item_class: 1,
            wear: 50,
            wear_max: 100,
            quantity: 1,
            ..Default::default()
        });
        player.inventory.bag[0] = Some(xlqy3_shared::models::ItemSlot {
            name: "神甲".into(),
            kind: 3,
            item_class: 4,
            wear: 50,
            wear_max: 100,
            quantity: 1,
            ..Default::default()
        });

        let (st, _) = svc.handle_session_action(
            &mut player,
            now_ms,
            V3ActionKind::MaterialRepair,
            "all",
            0,
            0,
            0,
            0,
            &mut rng,
        );
        assert!(st.ok, "money repair failed: {}", st.message);
        assert!(st.message.contains("已修理 2 件装备"), "msg={}", st.message);
        assert_eq!(player.gold, 200_000 - 3_000 - 75_000);
        assert_eq!(player.inventory.equip[7].as_ref().unwrap().wear, 100);
        assert_eq!(player.inventory.bag[0].as_ref().unwrap().wear, 100);

        // Save composable multi-dimensional equipment filter and verify S2cV3State mirrors all fields!
        let custom_filter = V3EquipFilterWire {
            auto_recycle: true,
            match_mode: 1,
            tier_mask: xlqy3_shared::v3::equipment::TIER_MASK_EXPLICIT | 0b0001_1000,
            slot_mask: 0b0000_0001,
            min_level: 60,
            affix_mask: 0b0011_0000,
            affix_match_all: true,
            affix_require_gold: true,
            protect_enchanted: true,
            protect_enhanced: false,
        };
        let (st_f, _) = svc.handle_session_action_with_filter(
            &mut player,
            now_ms,
            V3ActionKind::UpdateEquipFilter,
            "",
            0,
            3,
            2,
            1,
            custom_filter,
            &mut rng,
        );
        assert!(st_f.ok);
        assert!(!st_f.message.contains("寻道大千"));
        assert_eq!(st_f.filter, custom_filter);
    }
}
