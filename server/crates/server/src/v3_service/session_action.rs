use super::*;

/// The 活动大使 page where the dungeon `destination` of the 秘境卷轴 (an id or
/// a name) is entered; `None` for a place the scroll itself leads to.
pub(crate) fn dungeon_page(destination: &str) -> Option<&'static str> {
    use crate::rewards::ambassador::{CHOICE_TOWER, CHOICE_TRIALS};
    let cfg = v3_config::current();
    let id = &cfg.secret_realm_destination(destination)?.id;
    if id == crate::v3_rules::TOWER {
        return Some(CHOICE_TOWER);
    }
    xlqy3_shared::pet_mount::Trial::from_id(id).map(|_| CHOICE_TRIALS)
}

impl V3RuntimeService {
    /// Resolve a config map or dungeon alias to its concrete loaded map key and
    /// verified passable interior pixel entrance coordinates.
    pub fn resolve_map_destination(
        cfg: &xlqy3_shared::v3::config::V3ConfigBundle,
        map_name: &str,
    ) -> (String, u16, u16) {
        match map_name {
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
                    .filter(|d| dungeon_page(&d.id).is_none())
                    .find(|d| d.id == param_str || d.map_name == param_str)
                {
                    let gold = player.gold;
                    if gold < dest.entry_fee {
                        ok = false;
                        message = xlqy3_shared::tr!(
                            "钱不足，进入「{}」需要 {} 钱",
                            dest.label,
                            xlqy3_shared::v3::currency::format_money_zh(dest.entry_fee)
                        );
                    } else {
                        player.gold = gold - dest.entry_fee;
                        let (real_map, dest_x, dest_y) =
                            Self::resolve_map_destination(&cfg, &dest.map_name);
                        teleport = Some((real_map, dest_x, dest_y));
                        message = xlqy3_shared::tr!(
                            "消耗 {} 钱，传送至「{}」",
                            xlqy3_shared::v3::currency::format_money_zh(dest.entry_fee),
                            dest.label
                        );
                    }
                } else {
                    ok = false;
                    message = xlqy3_shared::tr!(fmt "未知秘境目的地：{param_str}");
                }
            }
            V3ActionKind::GachaPull | V3ActionKind::GachaPull10 => {
                let pulls: u64 = if action == V3ActionKind::GachaPull10 {
                    10
                } else {
                    1
                };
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
                        xlqy3_shared::tr!(fmt "缺少「{token_name}」，无法摇奖")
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
                                if !rec
                                    .titles
                                    .progress
                                    .mythic_pets_seen
                                    .contains(&out.item_name)
                                {
                                    rec.titles
                                        .progress
                                        .mythic_pets_seen
                                        .push(out.item_name.clone());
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

                    self.unsaved.record(rec);
                    let seq = self.next_gacha_pull_seq(now_ms);
                    self.gacha_pull_seqs.insert(name.clone(), seq);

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
                        xlqy3_shared::tr!(fmt "天兽令摇奖获得：{reward_desc}")
                    } else {
                        xlqy3_shared::tr!(fmt "天兽令十连召灵：{reward_desc}")
                    };
                }
            }
            V3ActionKind::UpdateEquipFilter => {
                if let Some(rec) = self.players.get_mut(&name) {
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
                    message = xlqy3_shared::tr!("已保存滤装规则").into();
                }
            }
            V3ActionKind::OneClickRecycle => {
                if let Some(mut rec) = self.players.remove(&name) {
                    let pet = crate::pets::pet_out(player).map(str::to_owned);
                    let active_pet_name = pet.as_deref();
                    if param_u64 > 0 {
                        match self.recycle_single_equip_at(
                            &mut rec,
                            &mut player.gold,
                            param_u64,
                            active_pet_name,
                            now_ms,
                            rng,
                        ) {
                            Ok((eq, summary)) => {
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
                                self.unsaved.record(&rec);
                                let tier_zh = match eq.tier {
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
                        let summary = self.one_click_recycle_at(
                            &mut rec,
                            &mut player.gold,
                            active_pet_name,
                            now_ms,
                            rng,
                        );
                        player.numen = player.numen.saturating_add(summary.numen_gained as i32);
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
                        self.players.insert(name.clone(), rec);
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
                }
            }
            V3ActionKind::TempEnchant24h => {
                if let Some(mut rec) = self.players.remove(&name) {
                    // `breaker@equip:7`: an ordinary item, by its place.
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
                    let enchanted = match worn_place {
                        Some(place) => {
                            Self::enchant_ordinary(&mut rec, player, place, enchant_id, now_ms)
                        }
                        None => {
                            let money = &mut player.gold;
                            self.enchant_equip(&mut rec, money, param_u64, enchant_id, now_ms)
                        }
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
                    self.players.insert(name.clone(), rec);
                }
            }
            V3ActionKind::TowerChallenge => {
                // Live sessions route `TowerChallenge` to `session::instance::enter_tower`
                // so players must enter and clear real 通天塔 combat floors. Never grant
                // free gold, shards, or ranking progress directly from a client packet.
                ok = false;
                message =
                    xlqy3_shared::tr!("请进入通天塔副本清怪通关，通关后自动结算本周排行与首通奖励")
                        .into();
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
                            self.unsaved.record(rec);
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
            }
            // These need the item catalogue: `session::v3::run_action`.
            V3ActionKind::ListEquipToStall
            | V3ActionKind::ListStackToStall
            | V3ActionKind::WearEquipment
            | V3ActionKind::RevertBody => {
                ok = false;
                message = xlqy3_shared::tr!("请通过实时摊位入口上架物品").into();
            }
            V3ActionKind::FilterPurify => {
                if let Some(rec) = self.players.get_mut(&name) {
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
            }
            V3ActionKind::AlchemyCraft => {
                if let Some(rec) = self.players.get_mut(&name) {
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
            }
            V3ActionKind::MaterialRepair => {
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
                    let cp =
                        compute_player_combat_power(player, None, self.players.get(&name), now_ms);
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

        let state = self.build_wire_summary(player, now_ms, ok, message);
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
                slot.v3_enchant_id.clear();
                slot.v3_enchant_value = 0;
                slot.v3_enchant_expires_ms = 0;
            }
        }
    }
}
