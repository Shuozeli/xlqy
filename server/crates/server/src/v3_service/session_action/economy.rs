use super::*;
use crate::items::ItemCatalogue;

impl V3RuntimeService {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn handle_filter_purify<R: Rng + ?Sized>(
        &mut self,
        player: &mut PlayerState,
        catalogue: &ItemCatalogue,
        cfg: &xlqy3_shared::v3::config::V3ConfigBundle,
        _name: &str,
        param_str: &str,
        param_u64: u64,
        rng: &mut R,
    ) -> (bool, String) {
        let mut next_inv = player.inventory.clone();
        let mut next_gold = player.gold;
        let mut store = world_bag::WorldBagStore::new(&mut next_inv, catalogue);
        match execute_filter_purify_with_money(
            &mut store,
            &mut next_gold,
            param_str,
            param_u64,
            &cfg.economy_cycle,
            rng,
        ) {
            Ok(out) => {
                player.inventory = next_inv;
                player.gold = next_gold;
                let crit_note = if out.crit_procs > 0 {
                    xlqy3_shared::tr!("（触发 {} 次暴击双倍！）", out.crit_procs)
                } else {
                    String::new()
                };
                let message = if out.byproduct_gained > 0 && !out.byproduct_sand.is_empty() {
                    xlqy3_shared::tr!(
                        "灵气滤鼎提纯 {} 次：获得「{}×{}」+ 副产「{}×{}」{}",
                        out.batches_done,
                        out.output_item,
                        out.output_gained,
                        out.byproduct_sand,
                        out.byproduct_gained,
                        crit_note
                    )
                } else {
                    xlqy3_shared::tr!(
                        "灵砂凝炼 {} 次：获得「{}×{}」（耗费 {} 钱）{}",
                        out.batches_done,
                        out.output_item,
                        out.output_gained,
                        xlqy3_shared::v3::currency::format_money_zh(out.money_spent),
                        crit_note
                    )
                };
                (true, message)
            }
            Err(e) => (false, e),
        }
    }

    pub(super) fn handle_alchemy_craft(
        &mut self,
        player: &mut PlayerState,
        catalogue: &ItemCatalogue,
        cfg: &xlqy3_shared::v3::config::V3ConfigBundle,
        _name: &str,
        param_str: &str,
        param_u64: u64,
    ) -> (bool, String) {
        let mut next_inv = player.inventory.clone();
        let mut next_gold = player.gold;
        let mut store = world_bag::WorldBagStore::new(&mut next_inv, catalogue);
        match execute_alchemy_craft(
            &mut store,
            &mut next_gold,
            param_str,
            param_u64.max(1),
            &cfg.economy_cycle,
        ) {
            Ok(out) => {
                player.inventory = next_inv;
                player.gold = next_gold;
                let fee_note = if out.money_spent > 0 {
                    xlqy3_shared::tr!(
                        "，催化费 {} 钱",
                        xlqy3_shared::v3::currency::format_money_zh(out.money_spent)
                    )
                } else {
                    String::new()
                };
                let message = xlqy3_shared::tr!(
                    "丹器合成成功：获得「{}×{}」{}",
                    out.output_item,
                    out.output_gained,
                    fee_note
                );
                (true, message)
            }
            Err(e) => (false, e),
        }
    }

    pub(super) fn handle_material_repair(
        &mut self,
        player: &mut PlayerState,
        catalogue: &ItemCatalogue,
        cfg: &xlqy3_shared::v3::config::V3ConfigBundle,
        _name: &str,
        param_str: &str,
    ) -> (bool, String) {
        let mut ok = true;
        let message;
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
            let mut store = world_bag::WorldBagStore::new(&mut player.inventory, catalogue);
            match execute_material_repair_tier(&mut store, tier, &cfg.economy_cycle) {
                Ok(out) => {
                    let damaged = |it: &ItemSlot| {
                        it.wear_max > 0
                            && it.wear < it.wear_max
                            && EquipTier::from_item_class(it.item_class.max(0) as u8) == tier
                    };
                    if let Some(item) = [&mut player.inventory.equip, &mut player.inventory.bag]
                        .into_iter()
                        .flat_map(|slots| slots.matching_mut(damaged).flatten())
                        .next()
                    {
                        item.wear = item.wear_max;
                    }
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
        } else {
            match self.material_repair_all_equipped_and_bag(player, catalogue) {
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
