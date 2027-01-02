use super::*;
use crate::items::ItemCatalogue;
use xlqy3_shared::models::Inventory;
use xlqy3_shared::v3::equipment::V3TempEnchant;

/// Whether `item` has lost durability and belongs to the tier being repaired.
fn needs_repair(item: &ItemSlot, tier: Option<EquipTier>) -> bool {
    item.wear_max > 0
        && item.wear < item.wear_max
        && tier.is_none_or(|tier| EquipTier::from_item_class(item.item_class.max(0) as u8) == tier)
}

const ENHANCE_SHARD_ITEM: &str = "强化宝石碎片";

fn credit_enhance_shards(
    inventory: &mut Inventory,
    rec: &mut V3PlayerRecord,
    catalogue: &ItemCatalogue,
    shards: u32,
) {
    if shards == 0 {
        return;
    }
    let left = world_bag::add_stack_to_bag_or_store(
        inventory,
        catalogue,
        ENHANCE_SHARD_ITEM,
        u64::from(shards),
        false,
    );
    if left > 0 {
        rec.bag.add_item(ENHANCE_SHARD_ITEM, 0, left, false, vec![]);
    }
}

impl V3RuntimeService {
    /// Direct 「钱」 repair across all damaged equipped & bag items (optionally
    /// restricted to a single equipment tier). Uses config-driven tier repair
    /// costs; a worn-down item spends its tier's 修器包 from `world.bag` instead
    /// when the player has one. Nothing is spent unless everything can be repaired.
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

        let mut kits: Vec<u64> = rules
            .by_tier
            .iter()
            .map(|rule| world_bag::count_bag_item(&player.inventory, &rule.kit_item) / rule.kit_count.max(1))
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
        for item in [&mut player.inventory.equip, &mut player.inventory.bag]
            .into_iter()
            .flat_map(|slots| {
                slots
                    .matching_mut(|item| needs_repair(item, tier_filter))
                    .flatten()
            })
        {
            item.wear = item.wear_max;
        }
        for (rule, used) in rules.by_tier.iter().zip(&kits_used) {
            if *used > 0 {
                world_bag::consume_bag_item(
                    &mut player.inventory,
                    &rule.kit_item,
                    used * rule.kit_count,
                );
            }
        }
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
    /// When money repair is enabled, deducts direct 「钱」; otherwise uses materials from `world.bag`.
    pub fn material_repair_all_equipped_and_bag(
        &mut self,
        player: &mut PlayerState,
        catalogue: &ItemCatalogue,
    ) -> Result<String, String> {
        if crate::v3_rules::is_money_repair_enabled() {
            return self.money_repair_equipped_and_bag(player, None);
        }
        let cfg = v3_config::current();
        self.ensure_player_record(player);
        let mut repaired = 0u32;
        let mut used_kits = 0u32;
        let mut used_raw = 0u32;
        let mut first_err: Option<String> = None;

        // Collect damaged slot locations first so we can mutate `player.inventory` cleanly.
        let mut targets: Vec<(bool, usize, EquipTier)> = Vec::new();
        for (idx, slot) in player.inventory.equip.iter().enumerate() {
            if let Some(item) = slot.as_ref().filter(|it| it.wear_max > 0 && it.wear < it.wear_max)
            {
                targets.push((true, idx, EquipTier::from_item_class(item.item_class.max(0) as u8)));
            }
        }
        for (idx, slot) in player.inventory.bag.iter().enumerate() {
            if let Some(item) = slot.as_ref().filter(|it| it.wear_max > 0 && it.wear < it.wear_max)
            {
                targets.push((false, idx, EquipTier::from_item_class(item.item_class.max(0) as u8)));
            }
        }

        for (is_equip, idx, tier) in targets {
            let mut store = world_bag::WorldBagStore::new(&mut player.inventory, catalogue);
            match execute_material_repair_tier(&mut store, tier, &cfg.economy_cycle) {
                Ok(out) => {
                    let slot = if is_equip {
                        player.inventory.equip.get_mut(idx).and_then(Option::as_mut)
                    } else {
                        player.inventory.bag.get_mut(idx).and_then(Option::as_mut)
                    };
                    if let Some(item) = slot {
                        item.wear = item.wear_max;
                    }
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

    /// One-click recycle all equipment in `player.inventory.bag` that fails `rule`.
    pub fn one_click_recycle_bag<R: Rng + ?Sized>(
        &self,
        player: &mut PlayerState,
        rec: &mut V3PlayerRecord,
        catalogue: &ItemCatalogue,
        now_ms: u64,
        rng: &mut R,
    ) -> RecycleSummary {
        let cfg = v3_config::current();
        let active_pet = crate::pets::pet_out(player).map(str::to_owned);
        let recycle_bonus = active_pet
            .as_deref()
            .and_then(|n| active_mythic_passive(n, &cfg.pets_gacha))
            .map(|p| p.recycle_money_bonus_pct)
            .unwrap_or(0);

        let mut to_recycle: Vec<(usize, EquipTier)> = Vec::new();
        for (idx, slot) in player.inventory.bag.iter().enumerate() {
            let Some(item) = slot else { continue };
            if item.kind > 6 || crate::quest_ring::is_rolled(item) {
                continue;
            }
            let level = catalogue
                .definition(&item.name)
                .and_then(|d| u16::try_from(d.requirements.level).ok())
                .unwrap_or(0);
            if !should_keep_bag_slot(item, level, now_ms, &rec.filter_rule) {
                to_recycle.push((
                    idx,
                    EquipTier::from_item_class(item.item_class.clamp(0, 4) as u8),
                ));
            }
        }
        if to_recycle.is_empty() {
            return RecycleSummary::default();
        }

        let mut tiers = Vec::with_capacity(to_recycle.len());
        let mut removed_ids = Vec::with_capacity(to_recycle.len());
        for (idx, tier) in to_recycle {
            if let Some(removed) = player.inventory.bag[idx].take() {
                removed_ids.push(removed.source_instance_id);
                tiers.push(tier);
            }
        }
        for id in removed_ids {
            player.inventory.note_source_item_removed(id);
        }

        let summary = recycle_tiers_batch(&tiers, &cfg.equipment_rules, recycle_bonus, rng);
        credit_money(
            &mut player.gold,
            summary.money_gained,
            cfg.economy.currency.max_balance,
        );
        player.numen = player.numen.saturating_add(summary.numen_gained as i32);
        credit_enhance_shards(
            &mut player.inventory,
            rec,
            catalogue,
            summary.enhance_gem_shards,
        );
        summary
    }

    /// Recycle a single equipment piece in `player.inventory.bag[slot_index]`.
    pub fn recycle_single_bag_slot<R: Rng + ?Sized>(
        &self,
        player: &mut PlayerState,
        rec: &mut V3PlayerRecord,
        catalogue: &ItemCatalogue,
        slot_index: usize,
        rng: &mut R,
    ) -> Result<(String, EquipTier, RecycleSummary), String> {
        let cfg = v3_config::current();
        let active_pet = crate::pets::pet_out(player).map(str::to_owned);
        let recycle_bonus = active_pet
            .as_deref()
            .and_then(|n| active_mythic_passive(n, &cfg.pets_gacha))
            .map(|p| p.recycle_money_bonus_pct)
            .unwrap_or(0);

        let Some(item) = player
            .inventory
            .bag
            .get(slot_index)
            .and_then(Option::as_ref)
        else {
            return Err(xlqy3_shared::tr!("未在背包中找到该装备").into());
        };
        if item.kind > 6 {
            return Err(xlqy3_shared::tr!("只能回收装备物品").into());
        }
        if item.bound || crate::quest_ring::is_rolled(item) {
            return Err(xlqy3_shared::tr!("绑定或任务装备无法回收").into());
        }
        if !item.inlay_stacks.is_empty() {
            return Err(xlqy3_shared::tr!("已镶嵌宝石的装备请先摘除宝石后再回收").into());
        }
        let item_name = item.name.clone();
        let tier = EquipTier::from_item_class(item.item_class.clamp(0, 4) as u8);
        if let Some(removed) = player.inventory.bag[slot_index].take() {
            player
                .inventory
                .note_source_item_removed(removed.source_instance_id);
        }
        let summary = recycle_tiers_batch(&[tier], &cfg.equipment_rules, recycle_bonus, rng);
        credit_money(
            &mut player.gold,
            summary.money_gained,
            cfg.economy.currency.max_balance,
        );
        player.numen = player.numen.saturating_add(summary.numen_gained as i32);
        credit_enhance_shards(
            &mut player.inventory,
            rec,
            catalogue,
            summary.enhance_gem_shards,
        );
        Ok((item_name, tier, summary))
    }

    /// The enchantment for a piece of `tier`, with its materials taken directly
    /// from `inventory.bag`. The caller takes the money.
    pub(super) fn buy_enchant(
        inventory: &mut Inventory,
        tier: EquipTier,
        direction_id: &str,
        now_ms: u64,
        money: u64,
    ) -> Result<(V3TempEnchant, TempEnchantReceipt), String> {
        let rules = &v3_config::current().equipment_rules;
        let directions = &rules.temporary_enchant.directions;
        let direction = directions.iter().find(|d| d.id == direction_id);
        let owned = |material: &str| world_bag::count_bag_item(inventory, material) as u32;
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
            world_bag::consume_bag_item(inventory, material, u64::from(count));
        }
        Ok(bought)
    }
}
