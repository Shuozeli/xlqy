//! Server-side XLQY 3.0 dynamic loot, 「天时灵气看板」, and central-china rare
//! drop dispatcher backed by `v3_config` (`data/v3/*.json`).

use rand::seq::SliceRandom;
use rand::Rng;
use xlqy3_shared::v3::config::{EquipTier, MapTrack};
use xlqy3_shared::v3::dynamic_rates::{
    build_sky_board_snapshot, compute_effective_multipliers, SkyBoardSnapshot, SoftPityState,
};
use xlqy3_shared::v3::equipment::{
    recycle_equipment_batch, roll_equipment_drop, should_keep_equipment, EquipFilterRule,
    RecycleSummary, V3EquipmentItem,
};

use crate::v3_config;

/// Build the live 「天时灵气看板」 HUD payload from active startup-loaded config.
pub fn current_sky_board(now_ms: u64) -> SkyBoardSnapshot {
    let cfg = v3_config::current();
    build_sky_board_snapshot(now_ms, &cfg.dynamic_rates)
}

/// Format the server-wide chat announcement when the 90-minute 华中 「灵气潮汐」
/// rotates to new maps, including clickable `[地图名 (x, y)]` entrance coords.
pub fn luck_tide_broadcast_message(now_ms: u64) -> String {
    let cfg = v3_config::current();
    let board = build_sky_board_snapshot(now_ms, &cfg.dynamic_rates);
    let coords: Vec<String> = board
        .luck_tide
        .active_maps
        .iter()
        .map(|m| {
            let [x, y] = cfg.policy_for_map(m).entrance;
            format!("[{m} ({x}, {y})]")
        })
        .collect();
    xlqy3_shared::tr!(
        "【灵气潮汐】当前为「{}」，华中 {} 进入灵气爆发（金词条/稀有掉落 {:.1}x）！",
        board.period.label,
        coords.join("、"),
        board.luck_tide.gold_affix_mult,
    )
}

#[derive(Debug, Clone, Default)]
pub struct MonsterKillLootOutcome {
    pub kept_equipment: Vec<V3EquipmentItem>,
    /// Self-found equipment drop provenance `(base_name, tier, gold_affix_count)`,
    /// captured before auto-recycle so recycled drops still count in `equip_codex`.
    pub dropped_equipment_meta: Vec<(String, EquipTier, u8)>,
    pub auto_recycled: RecycleSummary,
    pub enhance_gems: u32,
    pub rare_consumables: Vec<String>,
    pub bonus_beast_tokens: u32,
    /// What the monster leaves for the 24 h enchantments.
    pub enchant_material: Option<String>,
}

/// Resolve a single monster kill in XLQY 3.0:
/// 1. Computes 4-layer dynamic multipliers (calendar × luck tide × soft pity × pet bonus)
/// 2. Rolls equipment drop with auto-identification & pure-random affixes
/// 3. Applies 寻道大千 auto-filter/auto-recycle if enabled
/// 4. On 华中 maps, rolls `强化宝石` and rare consumables with independent soft pity
/// 5. On weekend/holiday, rolls bonus `天兽令`.
#[allow(clippy::too_many_arguments)]
pub fn resolve_monster_kill_loot<R: Rng + ?Sized>(
    now_ms: u64,
    map_name: &str,
    source_key: &str,
    central_grade: Option<&str>,
    next_item_uid: u64,
    base_equip_name: &str,
    slot_kind: u8,
    level: u16,
    filter: &EquipFilterRule,
    pity: &mut SoftPityState,
    pet_equip_drop_bonus_pct: i32,
    pet_recycle_money_bonus_pct: i32,
    pet_pity_speedup_pct: i32,
    rng: &mut R,
) -> MonsterKillLootOutcome {
    let cfg = v3_config::current();
    let mult = compute_effective_multipliers(
        now_ms,
        map_name,
        &cfg.map_policy,
        &cfg.dynamic_rates,
        pity,
        pet_equip_drop_bonus_pct,
        pet_pity_speedup_pct,
    );
    let mut out = MonsterKillLootOutcome::default();

    // 1. Equipment roll + auto-filter/auto-recycle
    let mut hit_gold_equip = false;
    if let Some(item) = roll_equipment_drop(
        source_key,
        next_item_uid,
        base_equip_name,
        slot_kind,
        level,
        mult,
        &cfg.equipment_rules,
        &cfg.dynamic_rates,
        rng,
    ) {
        let gold_cnt = item.gold_affix_count();
        hit_gold_equip = gold_cnt > 0;
        out.dropped_equipment_meta.push((
            item.name.clone(),
            item.tier,
            gold_cnt.min(4) as u8,
        ));
        if filter.auto_recycle_enabled && !should_keep_equipment(&item, filter) {
            out.auto_recycled = recycle_equipment_batch(
                &[item],
                &cfg.equipment_rules,
                pet_recycle_money_bonus_pct,
                rng,
            );
        } else {
            out.kept_equipment.push(item);
        }
    }

    let is_central = crate::v3_rules::is_central_china_map(map_name);
    if is_central {
        pity.record_gold_equip(hit_gold_equip);

        if let Some(grade) = central_grade {
            let cr = &cfg.equipment_rules.central_rare_drops;
            // 2. Enhance gem roll
            let base_gem = cr.enhance_gem_rates.get(grade).copied().unwrap_or(0.0);
            let hit_gem = base_gem > 0.0 && rng.gen::<f64>() < (base_gem * mult.enhance_gem_mult).min(0.5);
            pity.record_enhance_gem(hit_gem);
            if hit_gem {
                out.enhance_gems += 1;
            }

            // 3. Rare consumable roll
            let base_cons = cr.rare_consumable_rates.get(grade).copied().unwrap_or(0.0);
            let hit_cons =
                base_cons > 0.0 && rng.gen::<f64>() < (base_cons * mult.rare_consumable_mult).min(0.5);
            pity.record_rare_consumable(hit_cons);
            if hit_cons && !cr.rare_consumable_pool.is_empty() {
                let idx = rng.gen_range(0..cr.rare_consumable_pool.len());
                out.rare_consumables.push(cr.rare_consumable_pool[idx].clone());
            }
        }
    }

    // 4. Weekend / holiday bonus 天兽令
    let board = build_sky_board_snapshot(now_ms, &cfg.dynamic_rates);
    if board.period.bonus_beast_token_chance > 0.0
        && rng.gen::<f64>() < board.period.bonus_beast_token_chance
    {
        out.bonus_beast_tokens += 1;
    }

    // 5. 华东: a material for the 24 h enchantments
    let enchant = &cfg.equipment_rules.temporary_enchant;
    let in_east = cfg.policy_for_map(map_name).track == MapTrack::EastChina;
    if in_east && rng.gen::<f64>() < enchant.mob_material_chance {
        out.enchant_material = enchant
            .directions
            .choose(rng)
            .map(|direction| direction.mob_material.clone());
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::rngs::SmallRng;
    use rand::SeedableRng;

    #[test]
    fn luck_tide_broadcast_includes_clickable_coords() {
        let msg = luck_tide_broadcast_message(1_780_729_200_000);
        assert!(msg.contains("【灵气潮汐】"));
        assert!(msg.contains('[') && msg.contains(']'));
    }

    #[test]
    fn central_china_kill_loop_drops_gems_consumables_and_recycles_junk() {
        let mut rng = SmallRng::seed_from_u64(12345);
        let mut pity = SoftPityState::default();
        let filter = EquipFilterRule {
            auto_recycle_enabled: true,
            ..Default::default()
        };
        let mut kept = 0usize;
        let mut recycled = 0usize;
        let mut money = 0u64;
        let mut gems = 0u32;
        let mut rare_items = 0usize;

        // Simulate 400 red/blue elite kills in 武当山 on a Saturday.
        let sat_ms = 1_780_729_200_000_u64;
        for i in 0..400u64 {
            let res = resolve_monster_kill_loot(
                sat_ms,
                "武当山",
                "central_red_elite",
                Some("red_elite"),
                i + 1,
                "玄铁战刀",
                7,
                80,
                &filter,
                &mut pity,
                0,
                0,
                0,
                &mut rng,
            );
            kept += res.kept_equipment.len();
            recycled += res.auto_recycled.recycled_count;
            money += res.auto_recycled.money_gained;
            gems += res.enhance_gems;
            rare_items += res.rare_consumables.len();
        }
        assert!(kept > 50, "expected plenty of kept immortal/gold items");
        assert!(recycled > 50, "expected auto-recycled junk items");
        assert!(money > 100_000, "expected substantial recycled 钱");
        assert!(gems > 5, "expected 强化宝石 drops from central red elites");
        assert!(rare_items > 5, "expected rare consumable drops");
    }
}
