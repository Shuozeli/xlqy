use super::*;

impl V3RuntimeService {
    /// Build the authoritative binary `S2cV3State` payload for `player`.
    pub fn build_wire_state(
        &mut self,
        player: &PlayerState,
        now_ms: u64,
        ok: bool,
        message: String,
    ) -> V3StateWire {
        self.build_wire_summary(player, now_ms, ok, message)
    }

    /// The state without the pieces of 3.0's own bag.
    pub(crate) fn build_wire_summary(
        &mut self,
        player: &PlayerState,
        now_ms: u64,
        ok: bool,
        message: String,
    ) -> V3StateWire {
        let cfg = v3_config::current();
        let board = build_sky_board_snapshot(now_ms, &cfg.dynamic_rates);
        self.ensure_player_record(player);
        let this = &*self;
        let rec = &this.players[&player.name];
        let week = crate::dungeon::week_id_for_day(crate::dungeon::local_day_at(now_ms));
        let tower_ranks: Vec<V3TowerRankRowWire> = this
            .tower_board(week, 50)
            .iter()
            .zip(1u32..)
            .map(|(e, rank)| {
                let reward_preview = ranking_tier(rank, &cfg.dungeons_dailies)
                    .map(|t| {
                        let mut parts = Vec::new();
                        if t.beast_tokens > 0 {
                            parts.push(xlqy3_shared::tr!("天兽令×{}", t.beast_tokens));
                        }
                        if t.enhance_gems > 0 {
                            parts.push(xlqy3_shared::tr!("强化宝石×{}", t.enhance_gems));
                        }
                        if t.money > 0 {
                            parts.push(xlqy3_shared::tr!(
                                "{}钱",
                                xlqy3_shared::v3::currency::format_money_zh(t.money)
                            ));
                        }
                        parts.join("、")
                    })
                    .unwrap_or_else(|| xlqy3_shared::tr!("每周日 24:00 邮件发奖").into());
                V3TowerRankRowWire {
                    rank,
                    player_name: e.player_name.clone(),
                    profession: e.profession.clone(),
                    highest_floor: e.highest_floor,
                    clear_time_secs: (e.clear_time_ms / 1_000) as u32,
                    weekly_reward_preview: reward_preview,
                }
            })
            .collect();

        let token_name = &cfg.pets_gacha.gacha.token_item_name;
        let token_count = world_bag::count_bag_item(&player.inventory, token_name);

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
            .filter(|d| crate::v3_rules::can_enter_realm(player, &d.id))
            .map(|d| {
                let active_remaining_secs = if d.timed_tiers.is_empty() {
                    0
                } else {
                    rec.timed_realms
                        .get(&d.map_name)
                        .copied()
                        .unwrap_or(0)
                        .saturating_sub(now_ms)
                        / 1_000
                };
                V3RealmOptionWire {
                    id: d.id.clone(),
                    label: d.label.clone(),
                    map_name: d.map_name.clone(),
                    entry_fee: d.entry_fee,
                    timed_tiers: d
                        .timed_tiers
                        .iter()
                        .map(|t| V3TimedRealmTierWire {
                            minutes: t.minutes,
                            fee: t.fee,
                            label: t.label.clone(),
                        })
                        .collect(),
                    active_remaining_secs,
                }
            })
            .collect();

        let (active_timed_realm_map, active_timed_realm_remaining_secs) = cfg
            .economy
            .secret_realm_scroll
            .destinations
            .iter()
            .find(|d| !d.timed_tiers.is_empty() && d.map_name == player.map)
            .map(|d| {
                let rem = rec
                    .timed_realms
                    .get(&d.map_name)
                    .copied()
                    .unwrap_or(0)
                    .saturating_sub(now_ms)
                    / 1_000;
                (d.map_name.clone(), rem)
            })
            .unwrap_or_default();

        let last_gacha_reward = this
            .last_gacha_rewards
            .get(&player.name)
            .cloned()
            .unwrap_or_default();
        let gacha_pull_seq = this.gacha_pull_seqs.get(&player.name).copied().unwrap_or(0);
        let gacha_batch_results = this
            .last_gacha_batches
            .get(&player.name)
            .cloned()
            .unwrap_or_default();

        let mut titles_state = rec.titles.clone();
        prune_expired_titles(&mut titles_state, now_ms);
        let title_summary = compute_effective_titles(&titles_state, &cfg.titles, now_ms);
        let equipped_id = title_summary.active_overhead_id.clone();
        let titles: Vec<V3TitleEntryWire> = cfg
            .titles
            .titles
            .iter()
            .map(|def| {
                let owned_rec = titles_state.owned.iter().find(|o| o.id == def.id);
                let expires_remaining_secs =
                    owned_rec.map(|o| o.remaining_secs(now_ms)).unwrap_or(0);
                V3TitleEntryWire {
                    id: def.id.clone(),
                    name: def.name.clone(),
                    category: def.category.wire_code(),
                    tier: def.tier_wire_code(),
                    description: def.description.clone(),
                    condition_text: def.condition_text.clone(),
                    bonus_summary: def.bonus.format_zh(),
                    owned: owned_rec.is_some(),
                    equipped: owned_rec.is_some() && equipped_id == def.id,
                    timed: def.is_timed(),
                    expires_remaining_secs,
                }
            })
            .collect();
        let title_milestones: Vec<V3TitleMilestoneWire> = cfg
            .titles
            .milestones
            .iter()
            .map(|m| V3TitleMilestoneWire {
                required_count: m.required_count,
                label: m.label.clone(),
                bonus_summary: m.bonus.format_zh(),
                reached: title_summary.owned_count >= m.required_count,
            })
            .collect();

        let daily_caps: Vec<V3DailyCapWire> = rec
            .daily_caps
            .status_rows(now_ms, &cfg.economy_cycle.daily_core_caps)
            .into_iter()
            .filter(|r| r.limit > 0)
            .map(|r| V3DailyCapWire {
                key: r.key,
                label: r.label,
                used: r.used,
                limit: r.limit,
            })
            .collect();

        let cp = compute_player_combat_power(player, None, Some(rec), now_ms);
        let map_recs: Vec<V3MapRecWire> = build_map_recommendations(cp.total_cp, &cfg.map_policy)
            .into_iter()
            .map(|r| V3MapRecWire {
                map_name: r.map_name,
                track_code: match r.track {
                    MapTrack::City => 0,
                    MapTrack::EastChina => 1,
                    MapTrack::CentralChina => 2,
                    MapTrack::SecretRealm => 3,
                },
                difficulty_tier: r.difficulty_tier,
                tier_label: r.tier_label,
                recommended_cp_min: r.recommended_cp_min,
                recommended_cp_optimal: r.recommended_cp_optimal,
                status_code: r.status as u8,
                equip_drop_mult_x100: (r.equip_drop_mult * 100.0).round() as u32,
                gold_affix_mult_x100: (r.gold_affix_mult * 100.0).round() as u32,
                rare_drop_mult_x100: (r.rare_drop_mult * 100.0).round() as u32,
                material_tier_label: r.material_tier_label,
                land_scroll_selectable: r.land_scroll_selectable,
                entrance_x: r.entrance[0].clamp(0, i32::from(u16::MAX)) as u16,
                entrance_y: r.entrance[1].clamp(0, i32::from(u16::MAX)) as u16,
            })
            .collect();
        let combat_power = Some(V3CombatPowerWire {
            total_cp: cp.total_cp,
            offense_score: cp.offense_score,
            survival_score: cp.survival_score,
            gear_score: cp.gear_score,
            pet_score: cp.pet_score,
            mount_title_score: cp.mount_title_score,
            realm_label: cp.realm_label,
            advice: cp.advice,
        });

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
            filter_min_tier: rec.filter_rule.always_keep_min_tier as u8,
            filter_min_affixes: rec.filter_rule.min_affix_count as u8,
            filter_min_gold_affixes: rec.filter_rule.min_gold_affixes as u8,
            tower_ranks,
            titles,
            title_milestones,
            equipped_title_id: equipped_id,
            equipped_title_name: title_summary.active_overhead_name,
            equipped_title_tier: title_summary.active_overhead_tier,
            title_owned_count: title_summary.owned_count,
            title_total_bonus_summary: title_summary.total_bonus.format_zh(),
            gacha_pull_seq,
            gacha_batch_results,
            daily_caps,
            combat_power,
            map_recommendations: map_recs,
            open_sheet: 0,
            filter: V3EquipFilterWire {
                auto_recycle: rec.filter_rule.auto_recycle_enabled,
                match_mode: rec.filter_rule.match_mode,
                tier_mask: rec.filter_rule.tier_mask,
                slot_mask: rec.filter_rule.slot_mask,
                min_level: rec.filter_rule.min_level,
                affix_mask: rec.filter_rule.effective_affix_mask(),
                affix_match_all: rec.filter_rule.affix_match_all,
                affix_require_gold: rec.filter_rule.affix_require_gold,
                protect_enchanted: rec.filter_rule.protect_enchanted,
                protect_enhanced: rec.filter_rule.protect_enhanced,
            },
            wardrobe: Some(this.build_wardrobe_wire(rec, cfg)),
            active_timed_realm_map,
            active_timed_realm_remaining_secs,
        }
    }
}
