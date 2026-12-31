use super::*;
use xlqy3_shared::v3::equipment::V3TempEnchant;

/// Whether `item` has lost durability and belongs to the tier being repaired.
fn needs_repair(item: &xlqy3_shared::models::ItemSlot, tier: Option<EquipTier>) -> bool {
    item.wear_max > 0
        && item.wear < item.wear_max
        && tier.is_none_or(|tier| EquipTier::from_item_class(item.item_class.max(0) as u8) == tier)
}

impl V3RuntimeService {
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
                Some(it)
                    if it.name == item_name
                        && it.quantity > 0
                        && it.item_uid == 0
                        && it.expires_at_day == 0
                        && it.expires_at_ms == 0 =>
                {
                    Some((it.kind, u64::from(it.quantity), it.bound))
                }
                _ => None,
            };
            if let Some((kind, qty, bound)) = take {
                *slot = None;
                rec.bag.add_item(item_name, kind, qty, bound, vec![]);
                moved = moved.saturating_add(qty);
            }
        }
        moved
    }

    /// Direct 「钱」 repair across all damaged equipped & bag items (optionally
    /// restricted to a single equipment tier). Uses config-driven tier repair
    /// costs; a worn-down item spends its tier's 修器包 instead when the player
    /// has one. Nothing is spent unless everything can be repaired.
    pub fn money_repair_equipped_and_bag(
        &mut self,
        player: &mut PlayerState,
        tier_filter: Option<EquipTier>,
    ) -> Result<String, String> {
        if crate::social::is_feud_locked(player) {
            return Err(xlqy3_shared::tr!("仇杀锁定期间无法修理装备").to_string());
        }
        let cfg = v3_config::current();
        let rules = &cfg.economy_cycle.material_repair;
        self.ensure_player_record(player);
        let rec = self
            .players
            .get_mut(&player.name)
            .ok_or_else(|| xlqy3_shared::tr!("玩家数据未初始化").to_string())?;
        for rule in &rules.by_tier {
            Self::absorb_legacy_bag_item(player, rec, &rule.kit_item);
        }

        let mut kits: Vec<u64> = rules
            .by_tier
            .iter()
            .map(|rule| rec.bag.count_item(&rule.kit_item) / rule.kit_count.max(1))
            .collect();
        let mut kits_used = vec![0u64; kits.len()];
        let mut damaged_count = 0u32;
        let mut total_cost = 0u64;
        for item in player
            .inventory
            .equip
            .iter()
            .chain(player.inventory.bag.iter())
            .flatten()
            .filter(|item| needs_repair(item, tier_filter))
        {
            damaged_count += 1;
            let tier = EquipTier::from_item_class(item.item_class.max(0) as u8);
            let worn_down = i64::from(item.wear) * 100
                <= i64::from(item.wear_max) * i64::from(rules.kit_max_wear_percent);
            let kit = rules
                .by_tier
                .iter()
                .position(|rule| rule.tier == tier)
                .filter(|&row| worn_down && kits[row] > 0);
            if let Some(row) = kit {
                kits[row] -= 1;
                kits_used[row] += 1;
            } else {
                total_cost =
                    total_cost.saturating_add(crate::v3_rules::item_money_repair_cost(item));
            }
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
            .filter(|item| needs_repair(item, tier_filter))
        {
            item.wear = item.wear_max;
        }
        for (rule, used) in rules.by_tier.iter().zip(&kits_used) {
            if *used > 0 {
                rec.bag.consume_item(&rule.kit_item, used * rule.kit_count);
            }
        }
        self.unsaved.record(rec);
        let kits_used: u64 = kits_used.iter().sum();
        let cost = xlqy3_shared::v3::currency::format_money_zh(total_cost);
        if kits_used > 0 {
            return Ok(xlqy3_shared::tr!(
                "已修理 {} 件装备，消耗 {} 钱、{} 个修器包",
                damaged_count,
                cost,
                kits_used
            ));
        }
        Ok(xlqy3_shared::tr!(
            "已修理 {} 件装备，消耗 {} 钱",
            damaged_count,
            cost
        ))
    }

    /// One-click repair across all damaged equipped & bag items.
    /// When money repair is enabled, deducts direct 「钱」; otherwise uses materials.
    pub fn material_repair_all_equipped_and_bag(
        &mut self,
        player: &mut PlayerState,
    ) -> Result<String, String> {
        if crate::v3_rules::is_money_repair_enabled() {
            return self.money_repair_equipped_and_bag(player, None);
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
        self.unsaved.record(rec);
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
        money: &mut u64,
        active_pet_name: Option<&str>,
        rng: &mut R,
    ) -> RecycleSummary {
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        self.one_click_recycle_at(player, money, active_pet_name, now_ms, rng)
    }

    pub fn one_click_recycle_at<R: Rng + ?Sized>(
        &self,
        player: &mut V3PlayerRecord,
        money: &mut u64,
        active_pet_name: Option<&str>,
        _now_ms: u64,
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
        credit_money(
            money,
            summary.money_gained,
            cfg.economy.currency.max_balance,
        );
        if summary.enhance_gem_shards > 0 {
            player.bag.add_item(
                "强化宝石碎片",
                0,
                summary.enhance_gem_shards as u64,
                false,
                vec![],
            );
        }
        summary
    }

    pub fn recycle_single_equip_at<R: Rng + ?Sized>(
        &self,
        player: &mut V3PlayerRecord,
        money: &mut u64,
        item_uid: u64,
        active_pet_name: Option<&str>,
        _now_ms: u64,
        rng: &mut R,
    ) -> Result<(V3EquipmentItem, RecycleSummary), String> {
        let cfg = v3_config::current();
        let recycle_bonus = active_pet_name
            .and_then(|n| active_mythic_passive(n, &cfg.pets_gacha))
            .map(|p| p.recycle_money_bonus_pct)
            .unwrap_or(0);
        let Some((eq, summary)) =
            player
                .bag
                .recycle_equipment_by_uid(item_uid, &cfg.equipment_rules, recycle_bonus, rng)
        else {
            return Err(xlqy3_shared::tr!("未在装备背包中找到该装备").to_string());
        };
        credit_money(
            money,
            summary.money_gained,
            cfg.economy.currency.max_balance,
        );
        if summary.enhance_gem_shards > 0 {
            player.bag.add_item(
                "强化宝石碎片",
                0,
                summary.enhance_gem_shards as u64,
                false,
                vec![],
            );
        }
        Ok((eq, summary))
    }

    pub fn enchant_equip(
        &self,
        player: &mut V3PlayerRecord,
        money: &mut u64,
        item_uid: u64,
        direction_id: &str,
        now_ms: u64,
    ) -> Result<TempEnchantReceipt, String> {
        let piece = player
            .bag
            .equip_bag
            .iter()
            .find(|piece| piece.item_uid == item_uid)
            .ok_or(xlqy3_shared::tr!("未在装备背包中找到该装备"))?;
        if piece.has_active_enchant(now_ms) {
            return Err(xlqy3_shared::tr!("该装备限时附魔尚未到期，不可叠加时长").into());
        }
        let tier = piece.tier;
        let (enchant, receipt) = Self::buy_enchant(player, tier, direction_id, now_ms, *money)?;
        *money -= receipt.money_spent;
        for piece in &mut player.bag.equip_bag {
            if piece.item_uid == item_uid {
                piece.temp_enchant = Some(enchant.clone());
            }
        }
        Ok(receipt)
    }

    /// The enchantment for a piece of `tier`, with its materials taken from
    /// the bag. The caller takes the money.
    pub(super) fn buy_enchant(
        player: &mut V3PlayerRecord,
        tier: EquipTier,
        direction_id: &str,
        now_ms: u64,
        money: u64,
    ) -> Result<(V3TempEnchant, TempEnchantReceipt), String> {
        let rules = &v3_config::current().equipment_rules;
        let directions = &rules.temporary_enchant.directions;
        let direction = directions.iter().find(|d| d.id == direction_id);
        let owned = |material: &str| player.bag.count_item(material) as u32;
        let (mob, gathered) = direction.map_or((0, 0), |direction| {
            (
                owned(&direction.mob_material),
                owned(&direction.gather_material),
            )
        });
        let bought = price_temp_enchant(tier, direction_id, now_ms, rules, money, mob, gathered)?;
        let receipt = &bought.1;
        let spent = [
            (&receipt.mob_material, receipt.mob_material_spent),
            (&receipt.gather_material, receipt.gather_material_spent),
        ];
        for (material, count) in spent {
            player.bag.consume_item(material, u64::from(count));
        }
        Ok(bought)
    }
}
