use super::*;
use crate::items::ItemCatalogue;

/// Result of settling a live World Boss / Mount Boss kill.
/// - If the winner is online, the caller delivers `items` directly into the
///   winner's `world.bag` (actor immediately; non-actor via `CombatReward`).
/// - If the winner is offline (`online == false`), `settle_live_world_boss_kill`
///   records the drops safely in drain-only `rec.bag` so next login migrates
///   them into `world.bag` with zero loss.
#[derive(Debug, Clone)]
pub(crate) struct BossSettlement {
    pub(crate) owner: String,
    pub(crate) notice: String,
    pub(crate) items: Vec<ItemSlot>,
}

/// The drop table of a monster and, in 华中, its grade for gems and rare
/// goods. `npc_class`: 0 ordinary, 1 blue elite, 2 red elite, 3 and more a
/// boss, which drops like a red elite.
fn drop_table(map_name: &str, npc_class: u8) -> (&'static str, Option<&'static str>) {
    if !crate::v3_rules::is_central_china_map(map_name) {
        return ("east_normal", None);
    }
    match npc_class {
        0 => ("central_normal", Some("normal")),
        1 => ("central_blue_elite", Some("blue_elite")),
        _ => ("central_red_elite", Some("red_elite")),
    }
}

/// `soul_drop` of the 3.0 economy settings: now and then a 魔魄 on an ordinary
/// map. The copies of a map a dungeon runs in are no ordinary maps.
fn leave_soul<R: Rng + ?Sized>(
    player: &mut PlayerState,
    rec: &mut V3PlayerRecord,
    catalogue: &ItemCatalogue,
    map_name: &str,
    rng: &mut R,
) -> bool {
    let cfg = v3_config::current();
    let rule = &cfg.economy.soul_drop;
    let ordinary = !xlqy3_shared::map_key::is_instance_key(map_name)
        && rule.tracks.contains(&cfg.policy_for_map(map_name).track);
    if ordinary && rng.gen_ratio(1, rule.one_in) {
        let left = world_bag::add_stack_to_bag_or_store(
            &mut player.inventory,
            catalogue,
            &rule.item_name,
            1,
            true,
        );
        if left > 0 {
            rec.bag
                .add_item(rule.item_name.clone(), 0, left, true, Vec::new());
            return false;
        }
        return true;
    }
    false
}

impl V3RuntimeService {
    /// Hot-path live monster kill hook: rolls XLQY 3.0 4-layer dynamic drops,
    /// auto-identifies pure-random innate affixes, applies 寻道大千 auto-filter/
    /// auto-recycle, inserts kept gear & materials directly into `world.bag`
    /// (overflow `world.store`; 3,000-full fallback drain-only `rec.bag`), and
    /// returns `(optional_chat_notice, inventory_changed)`.
    #[allow(clippy::too_many_arguments)]
    pub fn on_live_monster_kill_notice<R: Rng + ?Sized>(
        &mut self,
        player: &mut PlayerState,
        catalogue: &ItemCatalogue,
        map_name: &str,
        npc_name: &str,
        npc_class: u8,
        now_ms: u64,
        rng: &mut R,
    ) -> (Option<xlqy3_shared::models::S2cMsg>, bool) {
        self.ensure_player_record(player);
        self.see(player);
        let name = player.name.clone();
        let pet = crate::pets::pet_out(player).map(str::to_owned);
        let mut notice = None;
        let mut inventory_changed = false;
        if let Some(mut rec) = self.players.remove(&name) {
            let (source_key, central_grade) = drop_table(map_name, npc_class);
            let hunter = Wearer::from(&*player).hunting_on(map_name);
            let piece = self.gear.roll(hunter, rng);
            let (outcome, inv_mutated) = self.process_monster_kill(
                player,
                &mut rec,
                catalogue,
                now_ms,
                map_name,
                source_key,
                central_grade,
                &piece.name,
                piece.place,
                piece.level,
                pet.as_deref(),
                rng,
            );
            inventory_changed |= inv_mutated;
            if outcome.auto_recycled.recycled_count > 0 {
                player.numen = player
                    .numen
                    .saturating_add(outcome.auto_recycled.numen_gained as i32);
                let text = xlqy3_shared::tr!(
                    "【自动回收】击杀「{}」掉落装备已回收，获得 {} 钱、{} 元神",
                    npc_name,
                    xlqy3_shared::v3::currency::format_money_zh(outcome.auto_recycled.money_gained),
                    outcome.auto_recycled.numen_gained
                );
                // Keep the one-time explanation visible even with gains hidden.
                notice = Some(if rec.filter_news != crate::v3_store::FilterNews::Known {
                    rec.filter_news = crate::v3_store::FilterNews::Known;
                    xlqy3_shared::chat_channel::system_text(
                        text + xlqy3_shared::tr!(
                            "。宝器及以下的装备默认自动回收，想留下就到背包的「滤装」里改"
                        ),
                    )
                } else {
                    xlqy3_shared::chat_channel::gain(text)
                });
            } else if let Some(eq) = outcome.kept_equipment.first() {
                let gold_cnt = eq.affixes.iter().filter(|a| a.is_gold).count();
                notice = Some(xlqy3_shared::chat_channel::system_text(xlqy3_shared::tr!(
                    "【极品掉落】击杀「{}」获得「{}」（词条{}条，金词条{}条），已存入背包！",
                    npc_name,
                    eq.name,
                    eq.affixes.len(),
                    gold_cnt
                )));
            }
            if leave_soul(player, &mut rec, catalogue, map_name, rng) {
                inventory_changed = true;
            }
            self.unsaved.record(&rec);
            self.players.insert(name, rec);
        }
        (notice, inventory_changed)
    }

    /// Record damage against a live World Boss. Strictly individual (no party
    /// aggregation); a pet's bonus is in the damage already.
    pub fn record_boss_damage(
        &mut self,
        boss_id: &str,
        attacker_name: &str,
        damage: u64,
    ) -> Result<(), String> {
        let boss = self
            .bosses
            .get_mut(boss_id)
            .ok_or_else(|| format!("unknown boss {boss_id}"))?;
        if !boss.alive {
            return Err(xlqy3_shared::tr!("Boss 尚未刷新或已被击杀").into());
        }
        boss.damage_ledger.record_damage(attacker_name, damage);
        Ok(())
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
            return Err(xlqy3_shared::tr!("Boss 已死亡").into());
        }
        let (owner_name, _) = boss
            .damage_ledger
            .owner()
            .ok_or_else(|| xlqy3_shared::tr!("无有效伤害归属").to_string())?;
        let owner = owner_name.to_string();
        boss.alive = false;
        self.unsaved.bosses = true;

        if boss.kind == BossKind::Mount {
            return self.finish_mount_boss(boss_id, owner, now_ms, rng);
        }
        if boss.kind == BossKind::Fixed {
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
    /// individual highest-damage contributor (no party share).
    /// - If `online(&owner)` is `true`, returns `BossSettlement.items` for the
    ///   caller to deliver straight into the winner's `world.bag` (actor directly;
    ///   non-actor online winner via `CombatReward`).
    /// - If `online(&owner)` is `false`, persists the drops in drain-only
    ///   `rec.bag` so the winner's next login auto-migrates them into `world.bag`
    ///   with zero loss.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn settle_live_world_boss_kill<R: Rng + ?Sized>(
        &mut self,
        boss_id: &str,
        boss_name: &str,
        contributions: &[(String, u64)],
        wearer: &dyn Fn(&str) -> Option<Wearer>,
        catalogue: &ItemCatalogue,
        now_ms: u64,
        rng: &mut R,
    ) -> Option<BossSettlement> {
        for (player_name, damage) in contributions {
            let _ = self.record_boss_damage(boss_id, player_name, (*damage).max(1));
        }
        let boss_in_central = self.bosses.get(boss_id).is_some_and(|b| {
            crate::v3_rules::is_central_china_map(&b.map_name)
                && !xlqy3_shared::map_key::is_instance_key(&b.map_name)
        });
        let boss_week_id =
            crate::dungeon::week_id_for_day(crate::dungeon::local_day_at(now_ms));
        let outcome = self.finish_boss_kill(boss_id, now_ms, rng).ok()?;
        let cfg = v3_config::current();
        let enhance_gem_name = cfg
            .equipment_rules
            .central_rare_drops
            .enhance_gem_name
            .clone();
        let token_name = cfg.pets_gacha.gacha.token_item_name.clone();
        match outcome {
            BossKillOutcome::Mount { owner, loot } => {
                if boss_in_central {
                    let rec = self.ensure_record_by_name(&owner);
                    rec.central_china_kills.record_kill(boss_week_id, true);
                    let snap = rec.clone();
                    self.unsaved.record(&snap);
                }
                let is_online = wearer(&owner).is_some();
                let winner = self.wearer(&owner, wearer);
                let settled = self.settle_mount_boss(
                    boss_id,
                    boss_name,
                    owner,
                    loot,
                    winner,
                    is_online,
                    catalogue,
                    rng,
                );
                Some(settled)
            }
            BossKillOutcome::Fixed { owner, loot } => {
                let is_online = wearer(&owner).is_some();
                let mut loot = loot;
                let winner = self.wearer(&owner, wearer);
                for eq in &mut loot.equipment {
                    let Some(wearer) = winner else { break };
                    let piece = self.gear.roll(wearer, rng);
                    (eq.name, eq.slot_kind, eq.level) = (piece.name, piece.place, piece.level);
                }
                let rec = self.ensure_record_by_name(&owner);
                if boss_in_central {
                    rec.central_china_kills.record_kill(boss_week_id, true);
                }
                let mut labels = Vec::new();
                let mut delivered = Vec::new();
                for mut eq in loot.equipment {
                    let gold_cnt = eq.affixes.iter().filter(|a| a.is_gold).count();
                    rec.equip_codex.record_drop(
                        &eq.name,
                        eq.tier.index() as u8,
                        gold_cnt.min(4) as u8,
                    );
                    if eq.tier == EquipTier::Divine && gold_cnt >= 3 {
                        let _ = unlock_title(
                            &mut rec.titles,
                            &cfg.titles,
                            "triple_gold_artisan",
                            now_ms,
                        );
                    }
                    if eq.tier == EquipTier::Divine && gold_cnt >= 4 {
                        let _ = unlock_title(
                            &mut rec.titles,
                            &cfg.titles,
                            "quad_gold_artisan",
                            now_ms,
                        );
                    }
                    labels.push(xlqy3_shared::tr!(
                        "[神器] {}({}词条/{}金)",
                        eq.name,
                        eq.affixes.len(),
                        gold_cnt
                    ));
                    eq.item_uid = 0;
                    if is_online {
                        if let Some(mut slot) = ordinary_equipment(catalogue, &eq, now_ms) {
                            slot.item_uid = 0;
                            delivered.push(slot);
                            continue;
                        }
                    }
                    rec.bag.add_equipment(eq);
                }
                if loot.enhance_gems > 0 && !enhance_gem_name.is_empty() {
                    labels.push(format!("{enhance_gem_name}×{}", loot.enhance_gems));
                    if is_online {
                        if let Ok(slot) = catalogue
                            .new_source_slot(&enhance_gem_name, loot.enhance_gems as u16)
                        {
                            delivered.push(slot);
                        } else {
                            rec.bag.add_item(
                                enhance_gem_name.clone(),
                                0,
                                u64::from(loot.enhance_gems),
                                false,
                                Vec::new(),
                            );
                        }
                    } else {
                        rec.bag.add_item(
                            enhance_gem_name.clone(),
                            0,
                            u64::from(loot.enhance_gems),
                            false,
                            Vec::new(),
                        );
                    }
                }
                let _ = unlock_title(&mut rec.titles, &cfg.titles, "boss_slayer_fixed", now_ms);
                let _ = unlock_title(&mut rec.titles, &cfg.titles, "first_divine_drop", now_ms);
                let snapshot = rec.clone();
                self.unsaved.record(&snapshot);
                let notice = xlqy3_shared::tr!(
                    "【世界Boss击杀】「{}」以最高伤害独享「{}」归属，必爆 {}！",
                    owner,
                    boss_name,
                    labels.join(" + ")
                );
                Some(BossSettlement {
                    owner,
                    notice,
                    items: delivered,
                })
            }
            BossKillOutcome::Rare { owner, loot } => {
                let is_online = wearer(&owner).is_some();
                let rec = self.ensure_record_by_name(&owner);
                if boss_in_central {
                    rec.central_china_kills.record_kill(boss_week_id, true);
                }
                let mut labels = Vec::new();
                let mut delivered = Vec::new();
                if let Some((mount_name, affixes)) = loot.mount_drop {
                    labels.push(xlqy3_shared::tr!(
                        "特殊坐骑「{}」({}词条)",
                        mount_name,
                        affixes.len()
                    ));
                    let tier = cfg.world_bosses.rare_mount_tier;
                    if is_online {
                        if let Some((slot, _make)) = world_bag::make_boss_mount_slot(
                            catalogue,
                            &mount_name,
                            tier,
                            affixes.clone(),
                            rng,
                        ) {
                            delivered.push(slot);
                        } else {
                            mount_bosses::give_mount(&mut rec.bag, &mount_name, tier, affixes, rng);
                        }
                    } else {
                        mount_bosses::give_mount(&mut rec.bag, &mount_name, tier, affixes, rng);
                    }
                    let _ = unlock_title(&mut rec.titles, &cfg.titles, "boss_affix_mount", now_ms);
                }
                let _ = unlock_title(&mut rec.titles, &cfg.titles, "boss_slayer_rare", now_ms);
                if loot.beast_tokens > 0 {
                    labels.push(format!("{token_name}×{}", loot.beast_tokens));
                    if is_online {
                        if let Ok(slot) =
                            catalogue.new_source_slot(&token_name, loot.beast_tokens as u16)
                        {
                            delivered.push(slot);
                        } else {
                            rec.bag.add_item(
                                token_name.clone(),
                                0,
                                u64::from(loot.beast_tokens),
                                false,
                                Vec::new(),
                            );
                        }
                    } else {
                        rec.bag.add_item(
                            token_name.clone(),
                            0,
                            u64::from(loot.beast_tokens),
                            false,
                            Vec::new(),
                        );
                    }
                }
                if loot.enhance_gems > 0 && !enhance_gem_name.is_empty() {
                    labels.push(format!("{enhance_gem_name}×{}", loot.enhance_gems));
                    if is_online {
                        if let Ok(slot) = catalogue
                            .new_source_slot(&enhance_gem_name, loot.enhance_gems as u16)
                        {
                            delivered.push(slot);
                        } else {
                            rec.bag.add_item(
                                enhance_gem_name.clone(),
                                0,
                                u64::from(loot.enhance_gems),
                                false,
                                Vec::new(),
                            );
                        }
                    } else {
                        rec.bag.add_item(
                            enhance_gem_name.clone(),
                            0,
                            u64::from(loot.enhance_gems),
                            false,
                            Vec::new(),
                        );
                    }
                }
                let snapshot = rec.clone();
                self.unsaved.record(&snapshot);
                let notice = xlqy3_shared::tr!(
                    "【全服稀有大Boss击杀】「{}」以最高伤害独享「{}」归属，爆出 {}！",
                    owner,
                    boss_name,
                    labels.join(" + ")
                );
                Some(BossSettlement {
                    owner,
                    notice,
                    items: delivered,
                })
            }
        }
    }

    /// Deliver `BossSettlement.items` directly into an online winner's `world.bag`
    /// (overflow `world.store`; 3,000-full fallback drain-only `rec.bag`).
    /// Returns whether `player.inventory` changed.
    pub(crate) fn deliver_boss_items(
        &mut self,
        player: &mut PlayerState,
        catalogue: &ItemCatalogue,
        items: Vec<ItemSlot>,
    ) -> bool {
        if items.is_empty() {
            return false;
        }
        let mut changed = false;
        let mut overflow = Vec::new();
        for mut item in items {
            item.item_uid = 0;
            match world_bag::add_to_bag_or_store(&mut player.inventory, catalogue, item) {
                Ok(_) => changed = true,
                Err(unplaced) => overflow.push(unplaced),
            }
        }
        if !overflow.is_empty() {
            let rec = self.ensure_player_record(player);
            for item in overflow {
                if item.kind <= 6 {
                    let place = match item.kind {
                        6 => 0,
                        0 => 1,
                        4 => 2,
                        1 => 3,
                        3 => 4,
                        5 => 5,
                        2 => 6,
                        _ => 0,
                    };
                    rec.bag.add_equipment(
                        xlqy3_shared::v3::equipment::V3EquipmentItem {
                            item_uid: 0,
                            name: item.name,
                            slot_kind: place,
                            tier: EquipTier::from_item_class(item.item_class.clamp(0, 4) as u8),
                            level: 0,
                            enhance_stars: item.enchant,
                            affixes: item.innate_affixes,
                            temp_enchant: None,
                        },
                    );
                } else if item.kind == crate::pet_mount::MOUNT_KIND {
                    rec.bag.add_mount(
                        item.name,
                        xlqy3_shared::v3::bag::MountMake {
                            item_class: item.item_class.clamp(0, 4) as u8,
                            appearance_flags: item.appearance_flags,
                        },
                        item.innate_affixes,
                    );
                } else {
                    rec.bag.add_item(
                        item.name,
                        item.kind,
                        u64::from(item.quantity.max(1)),
                        item.bound,
                        item.innate_affixes,
                    );
                }
            }
            let snap = rec.clone();
            self.unsaved.record(&snap);
        }
        changed
    }

    /// Process a monster kill directly into `player.inventory.bag` (overflow
    /// `store`, 3,000-full fallback drain-only `rec.bag`) with 寻道大千
    /// auto-recycle, 6 mythic pet passives, and 华中 rare drops.
    #[allow(clippy::too_many_arguments)]
    pub fn process_monster_kill<R: Rng + ?Sized>(
        &mut self,
        player: &mut PlayerState,
        rec: &mut V3PlayerRecord,
        catalogue: &ItemCatalogue,
        now_ms: u64,
        map_name: &str,
        source_key: &str,
        central_grade: Option<&str>,
        base_equip_name: &str,
        slot_kind: u8,
        level: u16,
        active_pet_name: Option<&str>,
        rng: &mut R,
    ) -> (MonsterKillLootOutcome, bool) {
        let cfg = v3_config::current();
        prune_expired_titles(&mut rec.titles, now_ms);
        let title_summary = compute_effective_titles(&rec.titles, &cfg.titles, now_ms);
        let title_drop_bonus = title_summary.total_bonus.drop_rate_pct.round() as i32;
        let passive = active_pet_name.and_then(|n| active_mythic_passive(n, &cfg.pets_gacha));
        let drop_bonus = passive
            .map(|p| p.equip_drop_bonus_pct)
            .unwrap_or(0)
            .saturating_add(title_drop_bonus);
        let recycle_bonus = passive.map(|p| p.recycle_money_bonus_pct).unwrap_or(0);
        let pity_speedup = passive.map(|p| p.pity_step_speedup_pct).unwrap_or(0);

        let mut outcome = resolve_monster_kill_loot(
            now_ms,
            map_name,
            source_key,
            central_grade,
            0,
            base_equip_name,
            slot_kind,
            level,
            &rec.filter_rule,
            &mut rec.soft_pity,
            drop_bonus,
            recycle_bonus,
            pity_speedup,
            rng,
        );

        // 金猪: more money from a kill, on top of its share for recycling.
        let kill_bonus = passive.map_or(0, |p| p.kill_money_bonus_pct.max(0)) as u64;
        let gained = &mut outcome.auto_recycled.money_gained;
        *gained = gained.saturating_mul(100 + kill_bonus) / 100;

        let mut inv_changed = false;
        let is_central = central_grade.is_some();
        if let Some(grade) = central_grade {
            if !xlqy3_shared::map_key::is_instance_key(map_name) {
                let week_id =
                    crate::dungeon::week_id_for_day(crate::dungeon::local_day_at(now_ms));
                rec.central_china_kills
                    .record_kill(week_id, grade != "normal");
            }
        }
        for (eq_name, tier, gold_cnt) in &outcome.dropped_equipment_meta {
            rec.equip_codex
                .record_drop(eq_name, tier.index() as u8, *gold_cnt);
        }
        for eq in &outcome.kept_equipment {
            let gold_cnt = eq.affixes.iter().filter(|a| a.is_gold).count();
            if is_central && gold_cnt > 0 {
                let _ = unlock_title(
                    &mut rec.titles,
                    &cfg.titles,
                    "first_huazhong_gold",
                    now_ms,
                );
            }
            if eq.tier == EquipTier::Divine {
                let _ = unlock_title(&mut rec.titles, &cfg.titles, "first_divine_drop", now_ms);
                if gold_cnt >= 3 {
                    let _ = unlock_title(
                        &mut rec.titles,
                        &cfg.titles,
                        "triple_gold_artisan",
                        now_ms,
                    );
                }
                if gold_cnt >= 4 {
                    let _ = unlock_title(
                        &mut rec.titles,
                        &cfg.titles,
                        "quad_gold_artisan",
                        now_ms,
                    );
                }
            }
            if let Some(mut slot) = ordinary_equipment(catalogue, eq, now_ms) {
                slot.item_uid = 0;
                if world_bag::add_to_bag_or_store(&mut player.inventory, catalogue, slot).is_ok() {
                    inv_changed = true;
                } else {
                    rec.bag.add_equipment(eq.clone());
                }
            } else {
                rec.bag.add_equipment(eq.clone());
            }
        }
        if outcome.auto_recycled.recycled_count > 0 {
            rec.titles.progress.recycled_equips_total = rec
                .titles
                .progress
                .recycled_equips_total
                .saturating_add(outcome.auto_recycled.recycled_count as u64);
            if rec.titles.progress.recycled_equips_total >= 100 {
                let _ = unlock_title(&mut rec.titles, &cfg.titles, "recycle_100", now_ms);
            }
        }
        let cap = cfg.economy.currency.max_balance;
        let caps_cfg = &cfg.economy_cycle.daily_core_caps;
        if outcome.auto_recycled.money_gained > 0 {
            credit_money(&mut player.gold, outcome.auto_recycled.money_gained, cap);
        }
        let mut give_stack = |item_name: &str, count: u64| {
            let left = world_bag::add_stack_to_bag_or_store(
                &mut player.inventory,
                catalogue,
                item_name,
                count,
                false,
            );
            if left < count {
                inv_changed = true;
            }
            if left > 0 {
                rec.bag.add_item(item_name, 0, left, false, vec![]);
            }
        };
        if outcome.auto_recycled.enhance_gem_shards > 0 {
            give_stack("强化宝石碎片", u64::from(outcome.auto_recycled.enhance_gem_shards));
        }
        if let Some(material) = &outcome.enchant_material {
            give_stack(material, 1);
        }
        if outcome.enhance_gems > 0 {
            let (granted, _) = rec.daily_caps.claim(
                now_ms,
                DailyCoreCapKind::EnhanceGem,
                outcome.enhance_gems,
                caps_cfg,
            );
            if granted > 0 {
                give_stack("强化宝石", u64::from(granted));
            }
        }
        for name in &outcome.rare_consumables {
            if let Some(cap_kind) = cap_kind_for_rare_consumable(name) {
                let (granted, _) = rec.daily_caps.claim(now_ms, cap_kind, 1, caps_cfg);
                if granted == 0 {
                    continue;
                }
            }
            give_stack(name, 1);
        }
        if outcome.bonus_beast_tokens > 0 {
            let (granted, _) = rec.daily_caps.claim(
                now_ms,
                DailyCoreCapKind::BeastToken,
                outcome.bonus_beast_tokens,
                caps_cfg,
            );
            if granted > 0 {
                give_stack("天兽令", u64::from(granted));
            }
        }
        (outcome, inv_changed)
    }
}
