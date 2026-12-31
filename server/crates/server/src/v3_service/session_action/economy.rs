use super::*;

impl V3RuntimeService {
    pub(super) fn handle_filter_purify<R: Rng + ?Sized>(
        &mut self,
        player: &mut PlayerState,
        cfg: &xlqy3_shared::v3::config::V3ConfigBundle,
        name: &str,
        param_str: &str,
        param_u64: u64,
        rng: &mut R,
    ) -> (bool, String) {
        let mut ok = true;
        let mut message = String::new();
        if let Some(rec) = self.players.get_mut(name) {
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
                &mut player.gold,
                param_str,
                param_u64,
                &cfg.economy_cycle,
                rng,
            ) {
                Ok(out) => {
                    self.unsaved.record(rec);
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
        (ok, message)
    }

    pub(super) fn handle_alchemy_craft(
        &mut self,
        player: &mut PlayerState,
        cfg: &xlqy3_shared::v3::config::V3ConfigBundle,
        name: &str,
        param_str: &str,
        param_u64: u64,
    ) -> (bool, String) {
        let mut ok = true;
        let mut message = String::new();
        if let Some(rec) = self.players.get_mut(name) {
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
                &mut player.gold,
                param_str,
                param_u64.max(1),
                &cfg.economy_cycle,
            ) {
                Ok(out) => {
                    self.unsaved.record(rec);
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
        (ok, message)
    }

    pub(super) fn handle_material_repair(
        &mut self,
        player: &mut PlayerState,
        cfg: &xlqy3_shared::v3::config::V3ConfigBundle,
        name: &str,
        param_str: &str,
    ) -> (bool, String) {
        let mut ok = true;
        let mut message = String::new();
        if crate::v3_rules::is_money_repair_enabled() {
            let tier_filter = param_str
                .strip_prefix("tier:")
                .and_then(|s| s.parse::<u8>().ok())
                .map(EquipTier::from_item_class);
            match self.money_repair_equipped_and_bag(player, tier_filter) {
                Ok(summary) => message = summary,
                Err(e) => {
                    ok = false;
                    message = e;
                }
            }
        } else if let Some(tier_str) = param_str.strip_prefix("tier:") {
            let tier_num = tier_str.parse::<u8>().unwrap_or(0);
            let tier = EquipTier::from_item_class(tier_num);
            if let Some(rec) = self.players.get_mut(name) {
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
                        self.unsaved.record(rec);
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
            match self.material_repair_all_equipped_and_bag(player) {
                Ok(summary) => message = summary,
                Err(e) => {
                    ok = false;
                    message = e;
                }
            }
        }
        (ok, message)
    }
}
