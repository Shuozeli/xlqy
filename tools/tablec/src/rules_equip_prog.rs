//! Compilers for `items/equipment_recycle.json` and `items/equipment_refine.json`.

use crate::common::InputLoader;
use crate::schema::xlqy_3::world_tables as fb;
use anyhow::{ensure, Result};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RecycleJson {
    format: String,
    schema_version: u32,
    #[serde(rename = "provenance")]
    _provenance: String,
    daily_caps: RecycleCapsJson,
    items: RecycleItemsJson,
    classes: Vec<RecycleClassJson>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RecycleCapsJson {
    enhance_gem: u16,
    refine_stone: u16,
    inlay_gem: u16,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RecycleItemsJson {
    enhance_gem: String,
    refine_stone: String,
    artifact_fragment: String,
    high_artifact_fragment: String,
    high_fragment_level: i32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RecycleClassJson {
    item_class: i32,
    gold: u64,
    numen: u32,
    guaranteed_artifact_fragment: u16,
    enhance_gem_ppm: u32,
    refine_stone_ppm: u32,
    inlay_gem_ppm: u32,
    artifact_fragment_ppm: u32,
}

pub fn compile_equipment_recycle<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::EquipmentRecycleTable<'a>>> {
    let src: RecycleJson = loader.read_json("items/equipment_recycle.json")?;
    ensure!(
        src.format == "xlqy-equipment-recycle" && src.schema_version == 1,
        "unsupported equipment_recycle format/version"
    );
    let recs: Vec<_> = src
        .classes
        .iter()
        .map(|c| {
            fb::RecycleClassRuleRecord::new(
                c.item_class,
                c.guaranteed_artifact_fragment,
                c.gold,
                c.numen,
                c.enhance_gem_ppm,
                c.refine_stone_ppm,
                c.inlay_gem_ppm,
                c.artifact_fragment_ppm,
            )
        })
        .collect();
    let format = Some(b.create_string(&src.format));
    let item_enhance_gem = Some(b.create_string(&src.items.enhance_gem));
    let item_refine_stone = Some(b.create_string(&src.items.refine_stone));
    let item_artifact_fragment = Some(b.create_string(&src.items.artifact_fragment));
    let item_high_artifact_fragment = Some(b.create_string(&src.items.high_artifact_fragment));
    let classes = Some(b.create_vector(&recs));
    Ok(fb::EquipmentRecycleTable::create(
        b,
        &fb::EquipmentRecycleTableArgs {
            format,
            schema_version: src.schema_version,
            cap_enhance_gem: src.daily_caps.enhance_gem,
            cap_refine_stone: src.daily_caps.refine_stone,
            cap_inlay_gem: src.daily_caps.inlay_gem,
            item_enhance_gem,
            item_refine_stone,
            item_artifact_fragment,
            item_high_artifact_fragment,
            high_fragment_level: src.items.high_fragment_level,
            classes,
        },
    ))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RefineJson {
    format: String,
    schema_version: u32,
    #[serde(rename = "provenance")]
    _provenance: String,
    stone: String,
    roll_cost: u16,
    lock_cost: u16,
    line_slots: Vec<RefineSlotsJson>,
    tiers: Vec<RefineTierJson>,
    pity: RefinePityJson,
    broadcast_tier: String,
    stats: Vec<RefineStatJson>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RefineSlotsJson {
    item_class: i32,
    lines: u8,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RefineTierJson {
    tier: String,
    weight: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RefinePityJson {
    purple_after: u32,
    gold_after: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RefineStatJson {
    stat: String,
    values: BTreeMap<String, [i32; 2]>,
}

pub fn compile_equipment_refine<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::EquipmentRefineTable<'a>>> {
    let src: RefineJson = loader.read_json("items/equipment_refine.json")?;
    ensure!(
        src.format == "xlqy-equipment-refine" && src.schema_version == 1,
        "unsupported equipment_refine format/version"
    );
    let slot_recs: Vec<_> = src
        .line_slots
        .iter()
        .map(|s| fb::RefineLineSlotRecord::new(s.item_class, s.lines))
        .collect();
    let tier_offs: Vec<_> = src
        .tiers
        .iter()
        .map(|t| {
            let tier = Some(b.create_string(&t.tier));
            fb::RefineTierWeightTable::create(
                b,
                &fb::RefineTierWeightTableArgs {
                    tier,
                    weight: t.weight,
                },
            )
        })
        .collect();
    let stat_offs: Vec<_> = src
        .stats
        .iter()
        .map(|st| {
            let r_offs: Vec<_> = st
                .values
                .iter()
                .map(|(tk, rng)| {
                    let tier = Some(b.create_string(tk));
                    fb::RefineStatRangeTable::create(
                        b,
                        &fb::RefineStatRangeTableArgs {
                            tier,
                            min_val: rng[0],
                            max_val: rng[1],
                        },
                    )
                })
                .collect();
            let stat = Some(b.create_string(&st.stat));
            let ranges = Some(b.create_vector(&r_offs));
            fb::RefineStatDeclTable::create(b, &fb::RefineStatDeclTableArgs { stat, ranges })
        })
        .collect();

    let format = Some(b.create_string(&src.format));
    let stone = Some(b.create_string(&src.stone));
    let line_slots = Some(b.create_vector(&slot_recs));
    let tiers = Some(b.create_vector(&tier_offs));
    let broadcast_tier = Some(b.create_string(&src.broadcast_tier));
    let stats = Some(b.create_vector(&stat_offs));
    Ok(fb::EquipmentRefineTable::create(
        b,
        &fb::EquipmentRefineTableArgs {
            format,
            schema_version: src.schema_version,
            stone,
            roll_cost: src.roll_cost,
            lock_cost: src.lock_cost,
            line_slots,
            tiers,
            pity_purple_after: src.pity.purple_after,
            pity_gold_after: src.pity.gold_after,
            broadcast_tier,
            stats,
        },
    ))
}
