use super::*;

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
fn leave_soul<R: Rng + ?Sized>(bag: &mut V3InfiniteBag, map_name: &str, rng: &mut R) {
    let cfg = v3_config::current();
    let rule = &cfg.economy.soul_drop;
    let ordinary = !xlqy3_shared::map_key::is_instance_key(map_name)
        && rule.tracks.contains(&cfg.policy_for_map(map_name).track);
    if ordinary && rng.gen_ratio(1, rule.one_in) {
        bag.add_item(rule.item_name.clone(), 0, 1, true, Vec::new());
    }
}

impl V3RuntimeService {
    /// Hot-path live monster kill hook: rolls XLQY 3.0 4-layer dynamic drops,
    /// auto-identifies pure-random innate affixes, applies 寻道大千 auto-filter/
    /// auto-recycle, and returns only the
    /// optional system chat notice without building an unused `V3StateWire`.
    pub fn on_live_monster_kill_notice<R: Rng + ?Sized>(
        &mut self,
        player: &mut PlayerState,
        map_name: &str,
        npc_name: &str,
        npc_class: u8,
        now_ms: u64,
        rng: &mut R,
    ) -> Option<xlqy3_shared::models::S2cMsg> {
        self.ensure_player_record(player);
        let name = player.name.clone();
        let pet = crate::pets::pet_out(player).map(str::to_owned);
        let mut notice = None;
        if let Some(mut rec) = self.players.remove(&name) {
            let (source_key, central_grade) = drop_table(map_name, npc_class);
            let hunter = Wearer::from(&*player).hunting_on(map_name);
            let piece = self.gear.roll(hunter, rng);
            let outcome = self.process_monster_kill(
                &mut rec,
                &mut player.gold,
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
                        text + xlqy3_shared::tr!("。宝器及以下的装备默认自动回收，想留下就到背包的「滤装」里改"),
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
            leave_soul(&mut rec.bag, map_name, rng);
            self.unsaved.record(&rec);
            self.players.insert(name, rec);
        }
        notice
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
    /// individual highest-damage contributor (no party share), persisting drops
    /// straight into the winner's V3 infinite bag and returning `(owner, notice)`.
    pub fn settle_live_world_boss_kill<R: Rng + ?Sized>(
        &mut self,
        boss_id: &str,
        boss_name: &str,
        contributions: &[(String, u64)],
        wearer: &dyn Fn(&str) -> Option<Wearer>,
        now_ms: u64,
        rng: &mut R,
    ) -> Option<(String, String)> {
        for (player_name, damage) in contributions {
            let _ = self.record_boss_damage(boss_id, player_name, (*damage).max(1));
        }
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
                let winner = self.wearer(&owner, wearer);
                let settled = self.settle_mount_boss(boss_id, boss_name, owner, loot, winner, rng);
                Some(settled)
            }
            BossKillOutcome::Fixed { owner, loot } => {
                let mut loot = loot;
                let winner = self.wearer(&owner, wearer);
                for eq in &mut loot.equipment {
                    let Some(wearer) = winner else { break };
                    let piece = self.gear.roll(wearer, rng);
                    (eq.name, eq.slot_kind, eq.level) = (piece.name, piece.place, piece.level);
                }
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
                        Vec::new(),
                    );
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
                    let tier = cfg.world_bosses.rare_mount_tier;
                    mount_bosses::give_mount(&mut rec.bag, &mount_name, tier, affixes, rng);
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
                        Vec::new(),
                    );
                }
                let snapshot = rec.clone();
                self.unsaved.record(&snapshot);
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
        money: &mut u64,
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
        let mut outcome = resolve_monster_kill_loot(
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

        // 金猪: more money from a kill, on top of its share for recycling.
        let kill_bonus = passive.map_or(0, |p| p.kill_money_bonus_pct.max(0)) as u64;
        let gained = &mut outcome.auto_recycled.money_gained;
        *gained = gained.saturating_mul(100 + kill_bonus) / 100;

        let is_central = central_grade.is_some();
        for eq in &outcome.kept_equipment {
            let gold_cnt = eq.affixes.iter().filter(|a| a.is_gold).count();
            if is_central && gold_cnt > 0 {
                let _ = unlock_title(
                    &mut player.titles,
                    &cfg.titles,
                    "first_huazhong_gold",
                    now_ms,
                );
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
            credit_money(money, outcome.auto_recycled.money_gained, cap);
        }
        if outcome.auto_recycled.enhance_gem_shards > 0 {
            player.bag.add_item(
                "强化宝石碎片",
                0,
                outcome.auto_recycled.enhance_gem_shards as u64,
                false,
                vec![],
            );
        }
        if let Some(material) = &outcome.enchant_material {
            player.bag.add_item(material.clone(), 0, 1, false, vec![]);
        }
        if outcome.enhance_gems > 0 {
            let (granted, _) = player.daily_caps.claim(
                now_ms,
                DailyCoreCapKind::EnhanceGem,
                outcome.enhance_gems,
                caps_cfg,
            );
            if granted > 0 {
                player
                    .bag
                    .add_item("强化宝石", 0, granted as u64, false, vec![]);
            }
        }
        for name in &outcome.rare_consumables {
            if let Some(cap_kind) = cap_kind_for_rare_consumable(name) {
                let (granted, _) = player.daily_caps.claim(now_ms, cap_kind, 1, caps_cfg);
                if granted == 0 {
                    continue;
                }
            }
            player.bag.add_item(name.clone(), 0, 1, false, vec![]);
        }
        if outcome.bonus_beast_tokens > 0 {
            let (granted, _) = player.daily_caps.claim(
                now_ms,
                DailyCoreCapKind::BeastToken,
                outcome.bonus_beast_tokens,
                caps_cfg,
            );
            if granted > 0 {
                player
                    .bag
                    .add_item("天兽令", 0, granted as u64, false, vec![]);
            }
        }
        outcome
    }
}
