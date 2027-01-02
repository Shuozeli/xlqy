use super::*;
use crate::items::ItemCatalogue;

impl V3RuntimeService {
    pub(super) fn handle_update_equip_filter(
        &mut self,
        name: &str,
        min_tier: u8,
        min_affixes: u8,
        min_gold_affixes: u8,
        filter: V3EquipFilterWire,
    ) -> String {
        if let Some(rec) = self.players.get_mut(name) {
            rec.filter_news = crate::v3_store::FilterNews::Known;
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
                rec.filter_rule.tier_mask = xlqy3_shared::v3::equipment::TIER_MASK_EXPLICIT
                    | xlqy3_shared::v3::equipment::EquipFilterRule::tier_mask_from_min(
                        rec.filter_rule.always_keep_min_tier,
                    );
            }
            self.unsaved.record(rec);
            return xlqy3_shared::tr!("已保存滤装规则").into();
        }
        String::new()
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn handle_one_click_recycle<R: Rng + ?Sized>(
        &mut self,
        player: &mut PlayerState,
        catalogue: &ItemCatalogue,
        cfg: &xlqy3_shared::v3::config::V3ConfigBundle,
        name: &str,
        param_str: &str,
        param_u64: u64,
        now_ms: u64,
        rng: &mut R,
    ) -> (bool, String) {
        let mut ok = true;
        let mut message = String::new();
        if let Some(mut rec) = self.players.remove(name) {
            if let Some(slot_str) = param_str.strip_prefix("bag:") {
                let Ok(slot_index) = slot_str.parse::<usize>() else {
                    self.players.insert(name.to_owned(), rec);
                    return (false, xlqy3_shared::tr!("无效的背包格位").into());
                };
                match self.recycle_single_bag_slot(player, &mut rec, catalogue, slot_index, rng) {
                    Ok((eq_name, tier, summary)) => {
                        rec.titles.progress.recycled_equips_total = rec
                            .titles
                            .progress
                            .recycled_equips_total
                            .saturating_add(summary.recycled_count as u64);
                        if rec.titles.progress.recycled_equips_total >= 100 {
                            let _ =
                                unlock_title(&mut rec.titles, &cfg.titles, "recycle_100", now_ms);
                        }
                        self.unsaved.record(&rec);
                        let tier_zh = match tier {
                            EquipTier::Mortal => xlqy3_shared::tr!("凡器"),
                            EquipTier::Spirit => xlqy3_shared::tr!("法器"),
                            EquipTier::Treasure => xlqy3_shared::tr!("宝器"),
                            EquipTier::Immortal => xlqy3_shared::tr!("仙器"),
                            EquipTier::Divine => xlqy3_shared::tr!("神器"),
                        };
                        let mut extra = String::new();
                        if summary.enhance_gem_shards > 0 {
                            extra.push_str(&xlqy3_shared::tr!(
                                "、强化宝石碎片×{}",
                                summary.enhance_gem_shards
                            ));
                        }
                        message = xlqy3_shared::tr!(
                            "单件回收【{}·{}】：获得 {} 钱、{} 元神{}",
                            tier_zh,
                            eq_name,
                            xlqy3_shared::v3::currency::format_money_zh(summary.money_gained),
                            summary.numen_gained,
                            extra
                        );
                    }
                    Err(e) => {
                        ok = false;
                        message = e;
                    }
                }
            } else if param_u64 > 0 {
                ok = false;
                message = xlqy3_shared::tr!("百宝囊已合并至背包，请在背包右键回收单件装备").into();
            } else {
                let summary =
                    self.one_click_recycle_bag(player, &mut rec, catalogue, now_ms, rng);
                rec.titles.progress.recycled_equips_total = rec
                    .titles
                    .progress
                    .recycled_equips_total
                    .saturating_add(summary.recycled_count as u64);
                if rec.titles.progress.recycled_equips_total >= 100 {
                    let _ = unlock_title(&mut rec.titles, &cfg.titles, "recycle_100", now_ms);
                }
                self.unsaved.record(&rec);
                let mut extra = String::new();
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
            self.players.insert(name.to_owned(), rec);
        }
        (ok, message)
    }

    pub(super) fn handle_temp_enchant_24h(
        &mut self,
        player: &mut PlayerState,
        cfg: &xlqy3_shared::v3::config::V3ConfigBundle,
        name: &str,
        param_str: &str,
        now_ms: u64,
    ) -> (bool, String) {
        let mut ok = true;
        let mut message = String::new();
        if let Some(mut rec) = self.players.remove(name) {
            // `breaker@equip:7` or `breaker@bag:0`.
            let (param_str, worn_place) = param_str
                .split_once('@')
                .map_or((param_str, None), |(id, place)| (id, Some(place)));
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
            let enchanted = match worn_place {
                Some(place) => Self::enchant_ordinary(player, place, enchant_id, now_ms),
                None => Err(xlqy3_shared::tr!("请从装备栏或背包中选择一件装备进行附魔").into()),
            };
            match enchanted {
                Ok(receipt) => {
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
                    self.unsaved.record(&rec);
                    let directions = &cfg.equipment_rules.temporary_enchant.directions;
                    let direction = directions.iter().find(|d| d.id == enchant_id);
                    message = xlqy3_shared::tr!(
                        "附魔成功：{}，24小时内有效（花费{}钱）",
                        direction.map_or("", |direction| direction.label.as_str()),
                        xlqy3_shared::v3::currency::format_money_zh(receipt.money_spent)
                    );
                }
                Err(e) => {
                    ok = false;
                    message = e;
                }
            }
            self.players.insert(name.to_owned(), rec);
        }
        (ok, message)
    }

    pub(super) fn handle_equip_title(
        &mut self,
        player: &mut PlayerState,
        cfg: &xlqy3_shared::v3::config::V3ConfigBundle,
        name: &str,
        param_str: &str,
        now_ms: u64,
    ) -> (bool, String) {
        let mut ok = true;
        let mut message = String::new();
        if let Some(rec) = self.players.get_mut(name) {
            let requested = (!param_str.trim().is_empty()).then_some(param_str);
            match equip_title(&mut rec.titles, &cfg.titles, requested, now_ms) {
                Ok(Some(title_name)) => {
                    let summary = compute_effective_titles(&rec.titles, &cfg.titles, now_ms);
                    player.active_title = summary.active_overhead_name;
                    player.active_title_tier = summary.active_overhead_tier;
                    player.title_bonuses = summary.total_bonus;
                    self.unsaved.record(rec);
                    message = xlqy3_shared::tr!(
                        "已佩戴称号【{}】（属性由称号图鉴收集自动生效，佩戴仅切换外观）",
                        title_name
                    );
                }
                Ok(None) => {
                    let summary = compute_effective_titles(&rec.titles, &cfg.titles, now_ms);
                    player.active_title.clear();
                    player.active_title_tier = 0;
                    player.title_bonuses = summary.total_bonus;
                    self.unsaved.record(rec);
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
        (ok, message)
    }
}
