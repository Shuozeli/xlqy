//! Compiler for `v3/economy_cycle.json`.

use crate::common::{str_vec, InputLoader};
use crate::enums::parse_equip_tier;
use crate::schema::xlqy_3::world_tables as fb;
use anyhow::Result;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct MatTierJson {
    tier: u8,
    label: String,
    mining: Vec<String>,
    gathering: Vec<String>,
    peeling: Vec<String>,
    combat_exclusive: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct PurifyRecipeJson {
    id: String,
    family: String,
    label: String,
    from_tier: u8,
    to_tier: u8,
    input_item: String,
    input_count: u64,
    catalyst_count: u64,
    #[serde(default)]
    money_fee: u64,
    #[serde(default)]
    extra_combat_item: Option<String>,
    #[serde(default)]
    extra_combat_count: u64,
    output_item: String,
    output_count: u64,
    #[serde(default)]
    byproduct_sand: String,
    #[serde(default)]
    byproduct_count: u64,
}

#[derive(Debug, Deserialize)]
struct PurifyJson {
    instant: bool,
    catalyst_item: String,
    crit_double_chance: f64,
    recipes: Vec<PurifyRecipeJson>,
}

#[derive(Debug, Deserialize)]
struct V3IngJson {
    item: String,
    count: u64,
}

#[derive(Debug, Deserialize)]
struct AlchemyJson {
    id: String,
    track: String,
    tier: u8,
    output_item: String,
    output_count: u64,
    effect_summary: String,
    player_only: bool,
    #[serde(default)]
    npc_reference_price: Option<u64>,
    #[serde(default)]
    money_fee: u64,
    ingredients: Vec<V3IngJson>,
}

#[derive(Debug, Deserialize)]
struct TierRepairJson {
    tier: String,
    kit_item: String,
    kit_count: u64,
    fallback_materials: Vec<V3IngJson>,
}

#[derive(Debug, Deserialize)]
struct MatRepairJson {
    money_cost_enabled: bool,
    allow_raw_material_fallback: bool,
    kit_max_wear_percent: u8,
    by_tier: Vec<TierRepairJson>,
}

#[derive(Debug, Deserialize)]
struct DailyCapsJson {
    scope: String,
    enhance_gem_field_cap: u32,
    enhance_talisman_field_cap: u32,
    mount_talisman_field_cap: u32,
    beast_token_daily_cap: u32,
}

#[derive(Debug, Deserialize)]
struct EconomyCycleJson {
    schema_version: u32,
    material_tiers: Vec<MatTierJson>,
    filter_purify: PurifyJson,
    alchemy_recipes: Vec<AlchemyJson>,
    material_repair: MatRepairJson,
    daily_core_caps: DailyCapsJson,
}

fn build_v3_ings<'a>(
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    ings: &[V3IngJson],
) -> flatbuffers::WIPOffset<flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<fb::V3RecipeIngredientTable<'a>>>> {
    let offs: Vec<_> = ings
        .iter()
        .map(|i| {
            let item = Some(b.create_string(&i.item));
            fb::V3RecipeIngredientTable::create(
                b,
                &fb::V3RecipeIngredientTableArgs {
                    item,
                    count: i.count,
                },
            )
        })
        .collect();
    b.create_vector(&offs)
}

pub fn compile_v3_economy_cycle<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::V3EconomyCycleTable<'a>>> {
    let src: EconomyCycleJson = loader.read_json("v3/economy_cycle.json")?;
    let mt_offs: Vec<_> = src
        .material_tiers
        .iter()
        .map(|t| {
            let label = Some(b.create_string(&t.label));
            let mining = Some(str_vec(b, &t.mining));
            let gathering = Some(str_vec(b, &t.gathering));
            let peeling = Some(str_vec(b, &t.peeling));
            let combat_exclusive = Some(str_vec(b, &t.combat_exclusive));
            fb::MaterialTierDefTable::create(
                b,
                &fb::MaterialTierDefTableArgs {
                    tier: t.tier,
                    label,
                    mining,
                    gathering,
                    peeling,
                    combat_exclusive,
                },
            )
        })
        .collect();
    let pr_offs: Vec<_> = src
        .filter_purify
        .recipes
        .iter()
        .map(|r| {
            let id = Some(b.create_string(&r.id));
            let family = Some(b.create_string(&r.family));
            let label = Some(b.create_string(&r.label));
            let input_item = Some(b.create_string(&r.input_item));
            let extra_combat_item = r.extra_combat_item.as_deref().map(|s| b.create_string(s));
            let output_item = Some(b.create_string(&r.output_item));
            let byproduct_sand = Some(b.create_string(&r.byproduct_sand));
            fb::FilterPurifyRecipeTable::create(
                b,
                &fb::FilterPurifyRecipeTableArgs {
                    id,
                    family,
                    label,
                    from_tier: r.from_tier,
                    to_tier: r.to_tier,
                    input_item,
                    input_count: r.input_count,
                    catalyst_count: r.catalyst_count,
                    money_fee: r.money_fee,
                    extra_combat_item,
                    has_extra_combat_item: r.extra_combat_item.is_some(),
                    extra_combat_count: r.extra_combat_count,
                    output_item,
                    output_count: r.output_count,
                    byproduct_sand,
                    byproduct_count: r.byproduct_count,
                },
            )
        })
        .collect();
    let al_offs: Vec<_> = src
        .alchemy_recipes
        .iter()
        .map(|a| {
            let id = Some(b.create_string(&a.id));
            let track = Some(b.create_string(&a.track));
            let output_item = Some(b.create_string(&a.output_item));
            let effect_summary = Some(b.create_string(&a.effect_summary));
            let ingredients = Some(build_v3_ings(b, &a.ingredients));
            fb::AlchemyRecipeTable::create(
                b,
                &fb::AlchemyRecipeTableArgs {
                    id,
                    track,
                    tier: a.tier,
                    output_item,
                    output_count: a.output_count,
                    effect_summary,
                    player_only: a.player_only,
                    npc_reference_price: a.npc_reference_price.unwrap_or(0),
                    has_npc_reference_price: a.npc_reference_price.is_some(),
                    money_fee: a.money_fee,
                    ingredients,
                },
            )
        })
        .collect();
    let mut rep_offs = Vec::with_capacity(src.material_repair.by_tier.len());
    for r in &src.material_repair.by_tier {
        let kit_item = Some(b.create_string(&r.kit_item));
        let fallback_materials = Some(build_v3_ings(b, &r.fallback_materials));
        rep_offs.push(fb::TierMaterialRepairTable::create(
            b,
            &fb::TierMaterialRepairTableArgs {
                tier: parse_equip_tier(&r.tier)?,
                kit_item,
                kit_count: r.kit_count,
                fallback_materials,
            },
        ));
    }
    let material_tiers = Some(b.create_vector(&mt_offs));
    let purify_catalyst_item = Some(b.create_string(&src.filter_purify.catalyst_item));
    let purify_recipes = Some(b.create_vector(&pr_offs));
    let alchemy_recipes = Some(b.create_vector(&al_offs));
    let repair_by_tier = Some(b.create_vector(&rep_offs));
    let caps_scope = Some(b.create_string(&src.daily_core_caps.scope));
    Ok(fb::V3EconomyCycleTable::create(
        b,
        &fb::V3EconomyCycleTableArgs {
            schema_version: src.schema_version,
            material_tiers,
            purify_instant: src.filter_purify.instant,
            purify_catalyst_item,
            purify_crit_double_chance: src.filter_purify.crit_double_chance,
            purify_recipes,
            alchemy_recipes,
            repair_money_cost_enabled: src.material_repair.money_cost_enabled,
            repair_allow_raw_material_fallback: src.material_repair.allow_raw_material_fallback,
            repair_kit_max_wear_percent: src.material_repair.kit_max_wear_percent,
            repair_by_tier,
            caps_scope,
            caps_enhance_gem_field: src.daily_core_caps.enhance_gem_field_cap,
            caps_enhance_talisman_field: src.daily_core_caps.enhance_talisman_field_cap,
            caps_mount_talisman_field: src.daily_core_caps.mount_talisman_field_cap,
            caps_beast_token_daily: src.daily_core_caps.beast_token_daily_cap,
        },
    ))
}

