//! Compilers for `v3/equipment_rules.json`, `v3/pets_gacha.json`, `v3/titles.json`.

use crate::common::{kv_f64_vec, str_vec, InputLoader};
use crate::enums::{parse_equip_tier};
use crate::schema::xlqy_3::world_tables as fb;
use anyhow::Result;
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Debug, Deserialize)]
struct MonsterDropTableJson {
    drop_chance: f64,
    tier_weights: BTreeMap<String, u32>,
}

#[derive(Debug, Deserialize)]
struct CentralRareDropsJson {
    enhance_gem_name: String,
    enhance_gem_rates: BTreeMap<String, f64>,
    rare_consumable_rates: BTreeMap<String, f64>,
    rare_consumable_pool: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct TierAffixRuleJson {
    count_weights: Vec<[u32; 2]>,
    base_gold_chance: f64,
    guaranteed_gold: bool,
}

#[derive(Debug, Deserialize)]
struct AffixDefJson {
    id: String,
    label: String,
    normal_range: [i32; 2],
    gold_range: [i32; 2],
    unit: String,
}

#[derive(Debug, Deserialize)]
struct RecycleYieldJson {
    money: u64,
    numen: u64,
    gem_shard_chance: f64,
}

#[derive(Debug, Deserialize)]
struct PerkCapsJson {
    crit_rate: f64,
    lifesteal: f64,
    damage_reduce: f64,
    hp_regen: f64,
    move_speed_steps_pct: Vec<f64>,
}

#[derive(Debug, Deserialize)]
struct EnchantTierCostJson {
    mob_material_count: u32,
    gather_material_count: u32,
    money_cost: u64,
}

#[derive(Debug, Deserialize)]
struct EnchantEffectJson {
    id: String,
    share: f64,
}

#[derive(Debug, Deserialize)]
struct EnchantDirJson {
    id: String,
    label: String,
    mob_material: String,
    gather_material: String,
    tier_values: [i32; 5],
    unit: String,
    effects: Vec<EnchantEffectJson>,
}

#[derive(Debug, Deserialize)]
struct TempEnchantJson {
    duration_seconds: u64,
    pause_on_trade: bool,
    mob_material_chance: f64,
    tier_costs: BTreeMap<String, EnchantTierCostJson>,
    directions: Vec<EnchantDirJson>,
}

#[derive(Debug, Deserialize)]
struct EquipRulesJson {
    schema_version: u32,
    allow_permanent_refine: bool,
    allow_shard_direct_exchange: bool,
    monster_drop_tables: BTreeMap<String, MonsterDropTableJson>,
    central_rare_drops: CentralRareDropsJson,
    tier_affix_rules: BTreeMap<String, TierAffixRuleJson>,
    affix_pool: Vec<AffixDefJson>,
    recycle_yields: BTreeMap<String, RecycleYieldJson>,
    perk_caps: PerkCapsJson,
    temporary_enchant: TempEnchantJson,
}

pub fn compile_v3_equipment_rules<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::V3EquipmentRulesTable<'a>>> {
    let src: EquipRulesJson = loader.read_json("v3/equipment_rules.json")?;
    let mut mdt_offs = Vec::with_capacity(src.monster_drop_tables.len());
    for (k, v) in &src.monster_drop_tables {
        let key = Some(b.create_string(k));
        let mut tw = Vec::with_capacity(v.tier_weights.len());
        for (tk, &w) in &v.tier_weights {
            tw.push(fb::TierWeightRecord::new(parse_equip_tier(tk)?, w));
        }
        let tier_weights = Some(b.create_vector(&tw));
        mdt_offs.push(fb::MonsterDropTableEntry::create(
            b,
            &fb::MonsterDropTableEntryArgs {
                key,
                drop_chance: v.drop_chance,
                tier_weights,
            },
        ));
    }
    let mut tar_offs = Vec::with_capacity(src.tier_affix_rules.len());
    for (tk, v) in &src.tier_affix_rules {
        let cw_offs: Vec<_> = v
            .count_weights
            .iter()
            .map(|p| fb::U32Pair::create(b, &fb::U32PairArgs { a: p[0], b: p[1] }))
            .collect();
        let count_weights = Some(b.create_vector(&cw_offs));
        tar_offs.push(fb::TierAffixRuleEntry::create(
            b,
            &fb::TierAffixRuleEntryArgs {
                tier: parse_equip_tier(tk)?,
                count_weights,
                base_gold_chance: v.base_gold_chance,
                guaranteed_gold: v.guaranteed_gold,
            },
        ));
    }
    let af_offs: Vec<_> = src
        .affix_pool
        .iter()
        .map(|a| {
            let id = Some(b.create_string(&a.id));
            let label = Some(b.create_string(&a.label));
            let unit = Some(b.create_string(&a.unit));
            fb::AffixDefTable::create(
                b,
                &fb::AffixDefTableArgs {
                    id,
                    label,
                    normal_min: a.normal_range[0],
                    normal_max: a.normal_range[1],
                    gold_min: a.gold_range[0],
                    gold_max: a.gold_range[1],
                    unit,
                },
            )
        })
        .collect();
    let mut ry_offs = Vec::with_capacity(src.recycle_yields.len());
    for (tk, v) in &src.recycle_yields {
        ry_offs.push(fb::RecycleYieldEntry::create(
            b,
            &fb::RecycleYieldEntryArgs {
                tier: parse_equip_tier(tk)?,
                money: v.money,
                numen: v.numen,
                gem_shard_chance: v.gem_shard_chance,
            },
        ));
    }
    let mut etc_offs = Vec::with_capacity(src.temporary_enchant.tier_costs.len());
    for (tk, v) in &src.temporary_enchant.tier_costs {
        etc_offs.push(fb::EnchantTierCostEntry::create(
            b,
            &fb::EnchantTierCostEntryArgs {
                tier: parse_equip_tier(tk)?,
                mob_material_count: v.mob_material_count,
                gather_material_count: v.gather_material_count,
                money_cost: v.money_cost,
            },
        ));
    }
    let ed_offs: Vec<_> = src
        .temporary_enchant
        .directions
        .iter()
        .map(|d| {
            let id = Some(b.create_string(&d.id));
            let label = Some(b.create_string(&d.label));
            let mob_material = Some(b.create_string(&d.mob_material));
            let gather_material = Some(b.create_string(&d.gather_material));
            let tier_values = Some(b.create_vector(&d.tier_values));
            let unit = Some(b.create_string(&d.unit));
            let ef_offs: Vec<_> = d
                .effects
                .iter()
                .map(|e| {
                    let eid = Some(b.create_string(&e.id));
                    fb::EnchantEffectTable::create(
                        b,
                        &fb::EnchantEffectTableArgs {
                            id: eid,
                            share: e.share,
                        },
                    )
                })
                .collect();
            let effects = Some(b.create_vector(&ef_offs));
            fb::EnchantDirectionTable::create(
                b,
                &fb::EnchantDirectionTableArgs {
                    id,
                    label,
                    mob_material,
                    gather_material,
                    tier_values,
                    unit,
                    effects,
                },
            )
        })
        .collect();

    let monster_drop_tables = Some(b.create_vector(&mdt_offs));
    let enhance_gem_name = Some(b.create_string(&src.central_rare_drops.enhance_gem_name));
    let enhance_gem_rates = Some(kv_f64_vec(b, &src.central_rare_drops.enhance_gem_rates));
    let rare_consumable_rates = Some(kv_f64_vec(b, &src.central_rare_drops.rare_consumable_rates));
    let rare_consumable_pool = Some(str_vec(b, &src.central_rare_drops.rare_consumable_pool));
    let tier_affix_rules = Some(b.create_vector(&tar_offs));
    let affix_pool = Some(b.create_vector(&af_offs));
    let recycle_yields = Some(b.create_vector(&ry_offs));
    let cap_move_speed_steps_pct = Some(b.create_vector(&src.perk_caps.move_speed_steps_pct));
    let enchant_tier_costs = Some(b.create_vector(&etc_offs));
    let enchant_directions = Some(b.create_vector(&ed_offs));
    Ok(fb::V3EquipmentRulesTable::create(
        b,
        &fb::V3EquipmentRulesTableArgs {
            schema_version: src.schema_version,
            allow_permanent_refine: src.allow_permanent_refine,
            allow_shard_direct_exchange: src.allow_shard_direct_exchange,
            monster_drop_tables,
            enhance_gem_name,
            enhance_gem_rates,
            rare_consumable_rates,
            rare_consumable_pool,
            tier_affix_rules,
            affix_pool,
            recycle_yields,
            cap_crit_rate: src.perk_caps.crit_rate,
            cap_lifesteal: src.perk_caps.lifesteal,
            cap_damage_reduce: src.perk_caps.damage_reduce,
            cap_hp_regen: src.perk_caps.hp_regen,
            cap_move_speed_steps_pct,
            enchant_duration_seconds: src.temporary_enchant.duration_seconds,
            enchant_pause_on_trade: src.temporary_enchant.pause_on_trade,
            enchant_mob_material_chance: src.temporary_enchant.mob_material_chance,
            enchant_tier_costs,
            enchant_directions,
        },
    ))
}

