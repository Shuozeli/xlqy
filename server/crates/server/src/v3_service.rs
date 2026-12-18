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
use xlqy3_shared::v3::bag::{
    build_equip_stall_tooltip, settle_v3_trade, StallTooltipView, V3InfiniteBag,
};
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
    pub bosses: BTreeMap<String, LiveBossInstance>,
    pub next_equip_uid: u64,
}

impl V3RuntimeService {
    pub fn new(store: V3SqliteStore) -> Self {
        Self {
            store,
            last_tide_window: None,
            bosses: BTreeMap::new(),
            next_equip_uid: 10_000,
        }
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
            boss.next_spawn_ms = now_ms.saturating_add(effective_boss_respawn_ms(
                def.respawn_minutes,
                board.period.boss_respawn_mult,
            ));
            let loot = roll_rare_world_boss_loot(def, &cfg.world_bosses, rng);
            Ok(BossKillOutcome::Rare { owner, loot })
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
}
