use super::*;

/// Compute a player's authoritative physics-linear XLQY 3.0 Combat Power breakdown
/// from their live combat stats, equipped V3 affixes/enchants, active pet/mount, and titles.
pub fn compute_player_combat_power(
    player: &PlayerState,
    effective: Option<crate::effects::EffectivePlayerStats>,
    rec: Option<&V3PlayerRecord>,
    now_ms: u64,
) -> CombatPowerBreakdown {
    let cfg = v3_config::current();
    let (
        phys_atk,
        mag_atk,
        phys_def,
        mag_def,
        life_max,
        acc,
        dodge,
        elem_atk,
        elem_def,
        crit_bonus,
    ) = if let Some(eff) = effective {
        (
            eff.attack.physical,
            eff.attack.magical,
            eff.defence.physical,
            eff.defence.magical,
            eff.life_max,
            eff.accuracy,
            eff.dodge,
            eff.attack.fire + eff.attack.lightning + eff.attack.ice + eff.attack.poison,
            eff.defence.fire + eff.defence.lightning + eff.defence.ice + eff.defence.poison,
            eff.critical_bonus,
        )
    } else {
        (
            player.phys_atk,
            player.magic_atk,
            player.phys_def,
            player.magic_def,
            player.life_max,
            player.accuracy,
            player.dodge,
            player.fire_atk + player.lightning_atk + player.ice_atk + player.poison_atk,
            player.fire_def + player.lightning_def + player.ice_def + player.poison_def,
            0,
        )
    };

    // Count equipped V3 innate gold affixes, active 24h enchants, pet tier & mount tier.
    let mut gold_affix_count = 0u32;
    let mut active_24h_enchants = 0u32;
    let mut pet_score = 0u64;
    let mut mount_score = 0u64;
    let lifesteal_pct = player.perks.lifesteal_pct;
    let mut dmg_reduce_pct = player.perks.damage_reduce_pct;
    let boss_dmg_pct = player.perks.boss_damage_pct;

    for (slot_idx, slot) in player.inventory.equip.iter().enumerate() {
        let Some(item) = slot else { continue };
        gold_affix_count += item
            .innate_affixes
            .iter()
            .filter(|affix| affix.is_gold)
            .count() as u32;
        if item.v3_enchant_expires_ms > now_ms && !item.v3_enchant_label.is_empty() {
            active_24h_enchants += 1;
        }
        // Equipment quality/star contribution even for native gear slots (0..=7).
        if slot_idx <= 7 {
            let cls = item.item_class.max(0) as u32;
            let ench = item.enchant.max(0) as u32;
            if cls >= 4 {
                gold_affix_count = gold_affix_count.saturating_add(1);
            }
            if ench >= 9 {
                dmg_reduce_pct += 1.5;
            }
        }
        // Mount slot (index 8)
        if slot_idx == 8 {
            let tier_base = match item.item_class.max(0) {
                0 => 400,
                1 => 900,
                2 => 2_200,
                3 => 5_500,
                _ => 12_000,
            };
            mount_score = mount_score
                .saturating_add(tier_base)
                .saturating_add(u64::from(item.enchant.max(0) as u32) * 350);
        }
        // Pet slot (index 9)
        if slot_idx == 9 {
            let mut p_base: u64 = match item.item_class.max(0) {
                0 => 400,
                1 => 1_000,
                2 => 2_400,
                3 => 6_000,
                _ => 14_000,
            };
            p_base = p_base.saturating_add(u64::from(item.pet_level.max(0) as u32) * 45);
            if active_mythic_passive(&item.name, &cfg.pets_gacha).is_some() {
                p_base = p_base.saturating_add(10_000);
            }
            pet_score = pet_score.saturating_add(p_base);
        }
    }

    // Include V3 infinite bag active enchants if equipped slot mirrors haven't synced yet.
    if let Some(r) = rec {
        let bag_enchants = r
            .bag
            .equip_bag
            .iter()
            .filter(|e| e.temp_enchant.as_ref().is_some_and(|t| t.is_active(now_ms)))
            .count() as u32;
        active_24h_enchants = active_24h_enchants.max(bag_enchants.min(4));
    }

    let title_owned = rec.map_or(0, |r| r.titles.owned.len() as u64);
    let title_score = title_owned * 280
        + (player.title_bonuses.attack_pct.max(0.0) * 180.0) as u64
        + (player.title_bonuses.defense_pct.max(0.0) * 140.0) as u64;

    compute_combat_power(&CombatPowerInput {
        level: player.level,
        phys_atk,
        mag_atk,
        phys_def,
        mag_def,
        life_max,
        accuracy: acc,
        dodge,
        elem_atk,
        elem_def,
        crit_pct: 5.0 + f64::from(crit_bonus.max(0)),
        lifesteal_pct,
        dmg_reduce_pct,
        boss_dmg_pct,
        gold_affix_count,
        active_24h_enchants,
        pet_score,
        mount_title_score: mount_score.saturating_add(title_score),
    })
}

/// Fast combat-loop lookup for `(outgoing_mult, incoming_mult)` map difficulty pressure.
pub fn map_underpower_multipliers(
    player: &PlayerState,
    effective: crate::effects::EffectivePlayerStats,
) -> (f64, f64) {
    let cfg = v3_config::current();
    let policy = cfg.policy_for_map(&player.map);
    if !policy.scale_monsters || policy.recommended_cp_min == 0 {
        return (1.0, 1.0);
    }
    let cp = compute_player_combat_power(player, Some(effective), None, 0);
    underpower_combat_multipliers(cp.total_cp, &policy, &cfg.map_policy.underpower_pressure)
}
