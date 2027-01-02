mod economy;
mod equipment;
mod travel;

use super::*;
use crate::items::ItemCatalogue;
pub(crate) use travel::dungeon_page;

impl V3RuntimeService {
    /// Execute an authoritative `C2sV3Action` against live `player` and `world.v3`.
    /// Returns `(S2cV3State payload, optional teleport destination (map_name, x, y))`.
    #[allow(clippy::too_many_arguments)]
    pub fn handle_session_action<R: Rng + ?Sized>(
        &mut self,
        player: &mut PlayerState,
        catalogue: &ItemCatalogue,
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
            catalogue,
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
        catalogue: &ItemCatalogue,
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
                (ok, message, teleport) =
                    self.handle_secret_realm_travel(player, cfg, param_str, param_u64, now_ms);
            }
            V3ActionKind::GachaPull | V3ActionKind::GachaPull10 => {
                (ok, message) = self.handle_gacha_pull(
                    player, catalogue, cfg, &name, action, now_ms, rng,
                );
            }
            V3ActionKind::UpdateEquipFilter => {
                message = self.handle_update_equip_filter(
                    &name,
                    min_tier,
                    min_affixes,
                    min_gold_affixes,
                    filter,
                );
            }
            V3ActionKind::OneClickRecycle => {
                (ok, message) = self.handle_one_click_recycle(
                    player, catalogue, cfg, &name, param_str, param_u64, now_ms, rng,
                );
            }
            V3ActionKind::TempEnchant24h => {
                (ok, message) =
                    self.handle_temp_enchant_24h(player, cfg, &name, param_str, now_ms);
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
                (ok, message) = self.handle_equip_title(player, cfg, &name, param_str, now_ms);
            }
            V3ActionKind::ListEquipToStall
            | V3ActionKind::ListStackToStall
            | V3ActionKind::WearEquipment => {
                ok = false;
                message =
                    xlqy3_shared::tr!("百宝囊已合并至背包，请直接在背包中穿戴或摆摊").into();
            }
            V3ActionKind::RevertBody => {
                ok = false;
                message = xlqy3_shared::tr!("请通过实时会话解除变身").into();
            }
            V3ActionKind::FilterPurify => {
                (ok, message) = self.handle_filter_purify(
                    player, catalogue, cfg, &name, param_str, param_u64, rng,
                );
            }
            V3ActionKind::AlchemyCraft => {
                (ok, message) = self.handle_alchemy_craft(
                    player, catalogue, cfg, &name, param_str, param_u64,
                );
            }
            V3ActionKind::MaterialRepair => {
                (ok, message) = self.handle_material_repair(
                    player, catalogue, cfg, &name, param_str,
                );
            }
            V3ActionKind::LandScrollTravel => {
                (ok, message, teleport) =
                    self.handle_land_scroll_travel(player, cfg, &name, param_str, now_ms);
            }
            V3ActionKind::UnlockCosmetic => {
                (ok, message) = self.handle_unlock_cosmetic(player, cfg, &name, param_str);
            }
            V3ActionKind::ApplyCosmetic => {
                let empty_pets = crate::pets::PetCatalogue::default();
                (ok, message) =
                    self.handle_apply_cosmetic(player, &empty_pets, cfg, &name, param_str);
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

    #[allow(clippy::too_many_arguments)]
    fn handle_gacha_pull<R: Rng + ?Sized>(
        &mut self,
        player: &mut PlayerState,
        catalogue: &ItemCatalogue,
        cfg: &xlqy3_shared::v3::config::V3ConfigBundle,
        name: &str,
        action: V3ActionKind,
        now_ms: u64,
        rng: &mut R,
    ) -> (bool, String) {
        let pulls: u64 = if action == V3ActionKind::GachaPull10 {
            10
        } else {
            1
        };
        let token_name = cfg.pets_gacha.gacha.token_item_name.clone();
        let total_available = world_bag::count_bag_item(&player.inventory, &token_name);
        if total_available < pulls {
            let message = if pulls == 1 {
                xlqy3_shared::tr!(fmt "缺少「{token_name}」，无法摇奖")
            } else {
                xlqy3_shared::tr!(
                    fmt "「{token_name}」不足：十连需要 {pulls} 枚，当前拥有 {total_available} 枚"
                )
            };
            return (false, message);
        }
        let Some(rec) = self.players.get_mut(name) else {
            return (true, String::new());
        };

        // Atomically deduct `pulls` tokens directly from `world.bag`.
        if !world_bag::consume_bag_item(&mut player.inventory, &token_name, pulls) {
            return (false, xlqy3_shared::tr!(fmt "缺少「{token_name}」，无法摇奖"));
        }

        let mut batch_wire = Vec::with_capacity(pulls as usize);
        let mut mythic_hits = 0u32;
        let mut rare_hits = 0u32;
        let mut growth_hits = 0u32;
        let mut highlight_names = Vec::new();
        let max_bal = cfg.economy.currency.max_balance;

        for _ in 0..pulls {
            let out = pull_beast_token(name, &mut rec.gacha_pity, &cfg.pets_gacha, rng);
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
                let left = world_bag::add_stack_to_bag_or_store(
                    &mut player.inventory,
                    catalogue,
                    &out.item_name,
                    u64::from(out.count),
                    false,
                );
                if left > 0 {
                    let item_kind: u8 = match out.tier {
                        GachaRewardTier::Mythic | GachaRewardTier::Rare => 8,
                        GachaRewardTier::Growth => 11,
                    };
                    rec.bag
                        .add_item(out.item_name.clone(), item_kind, left, false, vec![]);
                }
            }

            match out.tier {
                GachaRewardTier::Rare => {
                    let _ = unlock_title(&mut rec.titles, &cfg.titles, "first_rare_pet", now_ms);
                }
                GachaRewardTier::Mythic => {
                    let _ = unlock_title(&mut rec.titles, &cfg.titles, "first_mythic_pet", now_ms);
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
        self.gacha_pull_seqs.insert(name.to_owned(), seq);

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
            .insert(name.to_owned(), reward_desc.clone());
        self.last_gacha_batches.insert(name.to_owned(), batch_wire);
        let message = if pulls == 1 {
            xlqy3_shared::tr!(fmt "天兽令摇奖获得：{reward_desc}")
        } else {
            xlqy3_shared::tr!(fmt "天兽令十连召灵：{reward_desc}")
        };
        (true, message)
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
