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
use xlqy3_shared::models::PlayerState;
use xlqy3_shared::v3::bag::{
    build_equip_stall_tooltip, settle_v3_trade, StallTooltipView, V3InfiniteBag,
};
use xlqy3_shared::v3::codec::{
    V3ActionKind, V3AffixWire, V3EquipItemWire, V3RealmOptionWire, V3StackItemWire, V3StateWire,
    V3TideMapWire, V3TowerRankRowWire,
};
use xlqy3_shared::v3::config::EquipTier;
use xlqy3_shared::v3::currency::credit_money;
use xlqy3_shared::v3::dungeons_ranking::{
    claim_v3_quest, settle_weekly_tower_ranking, QuestClaimReceipt, TowerRankingEntry,
    TowerSettlementMail,
};
use xlqy3_shared::v3::dynamic_rates::{build_sky_board_snapshot, SkyBoardSnapshot};
use xlqy3_shared::v3::equipment::{
    apply_temp_enchant, upgrade_equipment_tier, RecycleSummary, TempEnchantReceipt,
    TierUpgradeReceipt,
};
use xlqy3_shared::v3::pets_gacha::{
    active_mythic_passive, apply_pet_bound_spring, pull_beast_token, GachaPullOutcome,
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
                })
        });
        rec.money = gold;
        rec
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
        let mut ranks = self.store.load_tower_week(&week_key).unwrap_or_default();
        ranks.sort_by(|a, b| {
            b.highest_floor
                .cmp(&a.highest_floor)
                .then_with(|| a.clear_time_ms.cmp(&b.clear_time_ms))
        });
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
        let cfg = v3_config::current();
        self.ensure_player_record(player);
        let name = player.name.clone();
        let mut teleport = None;
        let mut ok = true;
        let mut message = String::new();

        match action {
            V3ActionKind::Status => {}
            V3ActionKind::SecretRealmTravel => {
                if let Some(dest) = cfg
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
            V3ActionKind::GachaPull => {
                let token_name = cfg.pets_gacha.gacha.token_item_name.clone();
                let mut consumed = false;
                if let Some(rec) = self.players.get_mut(&name) {
                    consumed = rec.bag.consume_item(&token_name, 1);
                }
                if !consumed {
                    for slot in &mut player.inventory.bag {
                        if let Some(it) = slot {
                            if it.name == token_name && it.quantity > 0 {
                                it.quantity -= 1;
                                if it.quantity == 0 {
                                    *slot = None;
                                }
                                consumed = true;
                                break;
                            }
                        }
                    }
                }
                if !consumed {
                    ok = false;
                    message = format!("缺少「{token_name}」，无法摇奖");
                } else if let Some(rec) = self.players.get_mut(&name) {
                    let out = pull_beast_token(&name, &mut rec.gacha_pity, &cfg.pets_gacha, rng);
                    rec.bag.add_item(
                        out.item_name.clone(),
                        5,
                        out.count as u64,
                        false,
                        0,
                        0,
                        vec![],
                    );
                    let _ = self.store.save_player(rec, now_ms);
                    let reward_desc = format!("{} ×{}", out.item_name, out.count);
                    self.last_gacha_rewards
                        .insert(name.clone(), reward_desc.clone());
                    message = format!("天兽令摇奖获得：{reward_desc}");
                }
            }
            V3ActionKind::UpdateEquipFilter => {
                if let Some(rec) = self.players.get_mut(&name) {
                    rec.filter_rule.always_keep_min_tier = EquipTier::from_item_class(min_tier);
                    rec.filter_rule.min_affix_count = usize::from(min_affixes);
                    rec.filter_rule.min_gold_affixes = usize::from(min_gold_affixes);
                    let _ = self.store.save_player(rec, now_ms);
                    message = "已更新寻道大千自动过滤规则".into();
                }
            }
            V3ActionKind::OneClickRecycle => {
                if let Some(mut rec) = self.players.remove(&name) {
                    let summary = self.one_click_recycle(&mut rec, None, rng);
                    player.gold = rec.money;
                    player.numen = player.numen.saturating_add(summary.numen_gained as i32);
                    let _ = self.store.save_player(&rec, now_ms);
                    self.players.insert(name.clone(), rec);
                    message = format!(
                        "一键回收 {} 件装备，获得 {} 钱、{} 元神",
                        summary.recycled_count,
                        xlqy3_shared::v3::currency::format_money_zh(summary.money_gained),
                        summary.numen_gained
                    );
                }
            }
            V3ActionKind::TierUpgrade => {
                if let Some(mut rec) = self.players.remove(&name) {
                    rec.money = player.gold;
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
                    match self.enchant_equip(&mut rec, param_u64, enchant_id, now_ms) {
                        Ok(receipt) => {
                            player.gold = rec.money;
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
                let week_key = Self::current_week_key(now_ms);
                let prev = self
                    .store
                    .load_tower_week(&week_key)
                    .unwrap_or_default()
                    .into_iter()
                    .find(|e| e.player_name == name)
                    .map(|e| e.highest_floor)
                    .unwrap_or(0);
                let next_floor = (prev + 1).min(30);
                let prof = match player.profession as u8 {
                    0 => "释家",
                    1 => "儒家",
                    _ => "道家",
                };
                let _ = self.store.record_tower_entry(
                    &week_key,
                    &TowerRankingEntry {
                        player_name: name.clone(),
                        profession: prof.into(),
                        highest_floor: next_floor,
                        clear_time_ms: u64::from(60 + next_floor * 8) * 1_000,
                    },
                );
                let reward_money = 15_000 * u64::from(next_floor);
                credit_money(&mut player.gold, reward_money, cfg.economy.currency.max_balance);
                if let Some(rec) = self.players.get_mut(&name) {
                    rec.money = player.gold;
                    rec.bag
                        .add_item("神器碎片", 1, 1, false, 0, 0, vec![]);
                    let _ = self.store.save_player(rec, now_ms);
                }
                message = format!(
                    "通天塔第 {next_floor} 层通关！获得 {} 钱与神器碎片×1，已更新本周排行榜",
                    xlqy3_shared::v3::currency::format_money_zh(reward_money)
                );
            }
        }

        let state = self.build_wire_state(player, now_ms, ok, message);
        (state, teleport)
    }

    /// Live monster kill hook: rolls XLQY 3.0 4-layer dynamic drops, auto-identifies
    /// pure-random innate affixes, applies 寻道大千 auto-filter/auto-recycle, and
    /// returns `(optional system chat notice, updated S2cV3State)`.
    pub fn on_live_monster_kill<R: Rng + ?Sized>(
        &mut self,
        player: &mut PlayerState,
        map_name: &str,
        npc_name: &str,
        now_ms: u64,
        rng: &mut R,
    ) -> (Option<String>, V3StateWire) {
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
                notice = Some(format!(
                    "【寻道大千自动回收】击杀「{npc_name}」掉落装备已自动回收，获得 {} 钱、{} 元神",
                    xlqy3_shared::v3::currency::format_money_zh(outcome.auto_recycled.money_gained),
                    outcome.auto_recycled.numen_gained
                ));
            } else if let Some(eq) = outcome.kept_equipment.first() {
                let gold_cnt = eq.affixes.iter().filter(|a| a.is_gold).count();
                notice = Some(format!(
                    "【极品掉落】击杀「{npc_name}」自动鉴定获得「{}」（词条{}条，金词条{}条），已存入无限装备背包！",
                    eq.name,
                    eq.affixes.len(),
                    gold_cnt
                ));
            }
            let _ = self.store.save_player(&rec, now_ms);
            self.players.insert(name, rec);
        }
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
                    broadcasts.push(format!(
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
        let enhance_gem_name = cfg
            .economy
            .utility_shop
            .delisted_items
            .first()
            .cloned()
            .unwrap_or_default();
        let divine_shard_name = cfg
            .equipment_rules
            .tier_upgrades
            .last()
            .map(|r| r.material_name.clone())
            .unwrap_or_default();
        let token_name = cfg.pets_gacha.gacha.token_item_name.clone();
        match outcome {
            BossKillOutcome::Fixed { owner, loot } => {
                let rec = self.players.entry(owner.clone()).or_insert_with(|| {
                    self.store
                        .load_player(&owner)
                        .ok()
                        .flatten()
                        .unwrap_or_else(|| V3PlayerRecord {
                            player_name: owner.clone(),
                            money: 0,
                            bag: V3InfiniteBag::default(),
                            filter_rule: xlqy3_shared::v3::equipment::EquipFilterRule::default(),
                            soft_pity: xlqy3_shared::v3::dynamic_rates::SoftPityState::default(),
                            gacha_pity: xlqy3_shared::v3::pets_gacha::GachaPityState::default(),
                        })
                });
                let mut labels = Vec::new();
                for eq in loot.equipment {
                    let gold_cnt = eq.affixes.iter().filter(|a| a.is_gold).count();
                    labels.push(xlqy3_shared::tr!(
                        "[神器] {}({}词条/{}金)",
                        eq.name,
                        eq.affixes.len(),
                        gold_cnt
                    ));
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
                let _ = self.store.save_player(rec, now_ms);
                let notice = xlqy3_shared::tr!(
                    "【世界Boss击杀】「{}」以最高伤害独享「{}」归属，必爆 {}！",
                    owner,
                    boss_name,
                    labels.join(" + ")
                );
                Some((owner, notice))
            }
            BossKillOutcome::Rare { owner, loot } => {
                let rec = self.players.entry(owner.clone()).or_insert_with(|| {
                    self.store
                        .load_player(&owner)
                        .ok()
                        .flatten()
                        .unwrap_or_else(|| V3PlayerRecord {
                            player_name: owner.clone(),
                            money: 0,
                            bag: V3InfiniteBag::default(),
                            filter_rule: xlqy3_shared::v3::equipment::EquipFilterRule::default(),
                            soft_pity: xlqy3_shared::v3::dynamic_rates::SoftPityState::default(),
                            gacha_pity: xlqy3_shared::v3::pets_gacha::GachaPityState::default(),
                        })
                });
                let mut labels = Vec::new();
                if let Some((mount_name, affixes)) = loot.mount_drop {
                    labels.push(xlqy3_shared::tr!(
                        "特殊坐骑「{}」({}词条)",
                        mount_name,
                        affixes.len()
                    ));
                    rec.bag.add_item(mount_name, 9, 1, false, 0, 0, affixes);
                }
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
                let _ = self.store.save_player(rec, now_ms);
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
        let passive = active_pet_name.and_then(|n| active_mythic_passive(n, &cfg.pets_gacha));
        let drop_bonus = passive.map(|p| p.equip_drop_bonus_pct).unwrap_or(0);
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

        for eq in &outcome.kept_equipment {
            player.bag.add_equipment(eq.clone());
        }
        let cap = cfg.economy.currency.max_balance;
        if outcome.auto_recycled.money_gained > 0 {
            credit_money(&mut player.money, outcome.auto_recycled.money_gained, cap);
        }
        if outcome.auto_recycled.divine_shards > 0 {
            player.bag.add_item("神器碎片", 0, outcome.auto_recycled.divine_shards as u64, false, 0, 0, vec![]);
        }
        if outcome.auto_recycled.enhance_gem_shards > 0 {
            player.bag.add_item("强化宝石碎片", 0, outcome.auto_recycled.enhance_gem_shards as u64, false, 0, 0, vec![]);
        }
        if outcome.enhance_gems > 0 {
            player.bag.add_item("强化宝石", 0, outcome.enhance_gems as u64, false, 0, 0, vec![]);
        }
        for name in &outcome.rare_consumables {
            player.bag.add_item(name.clone(), 0, 1, false, 0, 0, vec![]);
        }
        if outcome.bonus_beast_tokens > 0 {
            player.bag.add_item("天兽令", 0, outcome.bonus_beast_tokens as u64, false, 0, 0, vec![]);
        }
        outcome
    }

    pub fn one_click_recycle<R: Rng + ?Sized>(
        &self,
        player: &mut V3PlayerRecord,
        active_pet_name: Option<&str>,
        rng: &mut R,
    ) -> RecycleSummary {
        let cfg = v3_config::current();
        let recycle_bonus = active_pet_name
            .and_then(|n| active_mythic_passive(n, &cfg.pets_gacha))
            .map(|p| p.recycle_money_bonus_pct)
            .unwrap_or(0);
        let summary = player.bag.one_click_recycle(
            &player.filter_rule,
            &cfg.equipment_rules,
            recycle_bonus,
            rng,
        );
        credit_money(&mut player.money, summary.money_gained, cfg.economy.currency.max_balance);
        if summary.divine_shards > 0 {
            player.bag.add_item("神器碎片", 0, summary.divine_shards as u64, false, 0, 0, vec![]);
        }
        if summary.enhance_gem_shards > 0 {
            player.bag.add_item("强化宝石碎片", 0, summary.enhance_gem_shards as u64, false, 0, 0, vec![]);
        }
        summary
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
        claim_v3_quest(q, &mut player.bag, &mut player.money, cfg.economy.currency.max_balance)
    }

    /// Idempotent weekly Sunday 24:00 通天塔 Ranking settlement.
    pub fn settle_tower_week(
        &self,
        week_key: &str,
        now_ms: u64,
    ) -> Result<Vec<TowerSettlementMail>, String> {
        let cfg = v3_config::current();
        let entries: Vec<TowerRankingEntry> = self.store.load_tower_week(week_key)?;
        let mails = settle_weekly_tower_ranking(entries, &cfg.dungeons_dailies);
        if !self.store.mark_week_settled(week_key, now_ms, mails.len())? {
            return Ok(Vec::new());
        }
        Ok(mails)
    }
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
        assert!(!st_gacha.last_gacha_reward.is_empty());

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
}
