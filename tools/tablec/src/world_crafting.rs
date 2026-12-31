//! Compiler for `items/crafting.json`.

use crate::common::{build_file_hash, kv_i32_vec, kv_u16_vec, kv_u8_vec, str_vec, InputLoader};
use crate::schema::xlqy_3::world_tables as fb;
use crate::world_crafting_types::*;
use anyhow::{ensure, Result};

fn build_paired<'a>(
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    p: &PairedSourceJson,
) -> flatbuffers::WIPOffset<fb::PairedCraftSourceTable<'a>> {
    let operation = Some(b.create_string(&p.operation));
    let server = Some(build_file_hash(b, &p.server));
    let client = Some(build_file_hash(b, &p.client));
    fb::PairedCraftSourceTable::create(
        b,
        &fb::PairedCraftSourceTableArgs {
            action: p.action.unwrap_or(0),
            has_action: p.action.is_some(),
            operation,
            server,
            client,
            client_matches_server: p.client_matches_server,
            section_occurrences: p.section_occurrences,
            effective_sections: p.effective_sections,
        },
    )
}

fn build_item_ref<'a>(
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    r: &ItemRefJson,
) -> flatbuffers::WIPOffset<fb::CraftItemRefTable<'a>> {
    let item_name = Some(b.create_string(&r.item_name));
    let item_id = Some(b.create_string(&r.item_id));
    fb::CraftItemRefTable::create(
        b,
        &fb::CraftItemRefTableArgs {
            item_name,
            item_id,
            available: r.available,
            quantity: r.quantity,
        },
    )
}

pub fn compile_crafting<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::CraftingCatalogueTable<'a>>> {
    let src: CraftingFileJson = loader.read_json("items/crafting.json")?;
    ensure!(src.schema_version == 1, "unsupported crafting schema");

    let op_order = Some(str_vec(b, &src.contract.operation_order));
    let decomp_cmp = Some(b.create_string(&src.contract.decomposition_comparison));
    let ep_cmp = Some(b.create_string(&src.contract.epuration_comparison));
    let contract = Some(fb::CraftContractTable::create(
        b,
        &fb::CraftContractTableArgs {
            operation_order: op_order,
            craft_container_slots: src.contract.craft_container_slots,
            craft_delay_seconds: src.contract.craft_delay_seconds,
            refinement_player_level_per_score: src.contract.refinement_player_level_per_score,
            life_skill_level_cap: src.contract.life_skill_level_cap,
            decomposition_roll_min: src.contract.decomposition_roll_min,
            decomposition_roll_max: src.contract.decomposition_roll_max,
            decomposition_comparison: decomp_cmp,
            epuration_roll_min: src.contract.epuration_roll_min,
            epuration_roll_max: src.contract.epuration_roll_max,
            epuration_comparison: ep_cmp,
            equipment_enhancement_star_cap: src.contract.equipment_enhancement_star_cap,
        },
    ));

    let rf: Vec<_> = src.sources.recipe_files.iter().map(|p| build_paired(b, p)).collect();
    let sf: Vec<_> = src.sources.special_files.iter().map(|p| build_paired(b, p)).collect();
    let ee_src = Some(build_paired(b, &src.sources.equipment_enhancement));

    let ls_offs: Vec<_> = src
        .life_skills
        .iter()
        .map(|l| {
            let name = Some(b.create_string(&l.name));
            let file_stem = Some(b.create_string(&l.file_stem));
            let craft_actions = Some(b.create_vector(&l.craft_actions));
            let source = Some(build_file_hash(b, &l.source));
            fb::LifeSkillDefinitionTable::create(
                b,
                &fb::LifeSkillDefinitionTableArgs {
                    name,
                    file_stem,
                    function_code: l.function,
                    max_level: l.max_level,
                    craft_actions,
                    source,
                },
            )
        })
        .collect();

    let rec_offs: Vec<_> = src
        .recipes
        .iter()
        .map(|r| {
            let operation = Some(b.create_string(&r.operation));
            let source_section = Some(b.create_string(&r.source_section));
            let output = Some(build_item_ref(b, &r.output));
            let required_skill = Some(b.create_string(&r.required_skill));
            let ings: Vec<_> = r.ingredients.iter().map(|i| build_item_ref(b, i)).collect();
            let ingredients = Some(b.create_vector(&ings));
            fb::CraftRecipeTable::create(
                b,
                &fb::CraftRecipeTableArgs {
                    action: r.action,
                    operation,
                    source_section,
                    source_line: r.source_line,
                    output,
                    required_skill,
                    required_skill_level: r.required_skill_level,
                    ingredients,
                    available: r.available,
                },
            )
        })
        .collect();

    let dec_offs: Vec<_> = src
        .decomposition
        .iter()
        .map(|d| {
            let source_section = Some(b.create_string(&d.source_section));
            let input = Some(build_item_ref(b, &d.input));
            let outs: Vec<_> = d
                .outputs_in_roll_order
                .iter()
                .map(|o| {
                    let item_name = Some(b.create_string(&o.item_name));
                    let item_id = Some(b.create_string(&o.item_id));
                    fb::DecompositionOutputTable::create(
                        b,
                        &fb::DecompositionOutputTableArgs {
                            item_name,
                            item_id,
                            available: o.available,
                            quantity: o.quantity,
                            odds_out_of_10000: o.odds_out_of_10000,
                        },
                    )
                })
                .collect();
            let outputs_in_roll_order = Some(b.create_vector(&outs));
            fb::DecompositionRuleTable::create(
                b,
                &fb::DecompositionRuleTableArgs {
                    source_section,
                    source_line: d.source_line,
                    input,
                    outputs_in_roll_order,
                    available: d.available,
                },
            )
        })
        .collect();

    let ep_offs: Vec<_> = src
        .epuration
        .iter()
        .map(|e| {
            let item_kind = Some(b.create_string(&e.item_kind));
            let source_section = Some(b.create_string(&e.source_section));
            let reqs = Some(kv_u16_vec(b, &e.requirements_by_target_quality));
            fb::EpurationRuleTable::create(
                b,
                &fb::EpurationRuleTableArgs {
                    item_kind,
                    source_section,
                    source_line: e.source_line,
                    requirements_by_target_quality: reqs,
                    success_odds_percent: e.success_odds_percent,
                },
            )
        })
        .collect();

    let ench_offs: Vec<_> = src
        .enchantments
        .iter()
        .map(|e| {
            let name = Some(b.create_string(&e.name));
            let ings: Vec<_> = e.ingredients.iter().map(|i| build_item_ref(b, i)).collect();
            let ingredients = Some(b.create_vector(&ings));
            fb::EnchantmentRuleTable::create(
                b,
                &fb::EnchantmentRuleTableArgs {
                    name,
                    source_line: e.source_line,
                    required_player_level: e.required_player_level,
                    appearance_flag: e.appearance_flag,
                    ingredients,
                    available: e.available,
                },
            )
        })
        .collect();

    let class_limits = Some(kv_u8_vec(b, &src.equipment_enhancement.class_limits));
    let star_recs: Vec<_> = src.equipment_enhancement.rules_by_star.iter().map(enhance_record).collect();
    let rules_by_star = Some(b.create_vector(&star_recs));
    let equipment_enhancement = Some(fb::EquipmentEnhancementTable::create(
        b,
        &fb::EquipmentEnhancementTableArgs {
            class_limits,
            rules_by_star,
        },
    ));

    let ref_offs: Vec<_> = src
        .refinement
        .iter()
        .map(|r| {
            let item_kind = Some(b.create_string(&r.item_kind));
            let source_section = Some(b.create_string(&r.source_section));
            let gold = Some(kv_i32_vec(b, &r.gold_by_target_score));
            let numen = Some(kv_i32_vec(b, &r.numen_by_target_score));
            let lvl = Some(kv_i32_vec(b, &r.level_multipliers));
            let ench = Some(kv_i32_vec(b, &r.enchant_multipliers));
            fb::RefinementRuleTable::create(
                b,
                &fb::RefinementRuleTableArgs {
                    item_kind,
                    source_section,
                    source_line: r.source_line,
                    gold_by_target_score: gold,
                    numen_by_target_score: numen,
                    level_multipliers: lvl,
                    enchant_multipliers: ench,
                },
            )
        })
        .collect();

    let sub_ik = Some(b.create_string(&src.sublimation.item_kind));
    let sub_sec = Some(b.create_string(&src.sublimation.source_section));
    let sub_pl = Some(kv_u8_vec(b, &src.sublimation.pet_level_by_target_score));
    let sub_g = Some(kv_i32_vec(b, &src.sublimation.gold_by_target_score));
    let sub_n = Some(kv_i32_vec(b, &src.sublimation.numen_by_target_score));
    let sublimation = Some(fb::SublimationRuleTable::create(
        b,
        &fb::SublimationRuleTableArgs {
            item_kind: sub_ik,
            source_section: sub_sec,
            source_line: src.sublimation.source_line,
            pet_level_by_target_score: sub_pl,
            gold_by_target_score: sub_g,
            numen_by_target_score: sub_n,
        },
    ));

    let counts = Some(fb::CraftCountsTable::create(
        b,
        &fb::CraftCountsTableArgs {
            operations: src.counts.operations,
            life_skills: src.counts.life_skills,
            recipe_section_occurrences: src.counts.recipe_section_occurrences,
            recipes: src.counts.recipes,
            available_recipes: src.counts.available_recipes,
            decomposition_rules: src.counts.decomposition_rules,
            enchantment_rules: src.counts.enchantment_rules,
            equipment_enhancement_rules: src.counts.equipment_enhancement_rules,
            epuration_families: src.counts.epuration_families,
            refinement_families: src.counts.refinement_families,
            sublimation_families: src.counts.sublimation_families,
            unavailable_recipe_outputs: src.counts.unavailable_recipe_outputs,
            unavailable_materials: src.counts.unavailable_materials,
        },
    ));

    let recipe_files = Some(b.create_vector(&rf));
    let special_files = Some(b.create_vector(&sf));
    let life_skills = Some(b.create_vector(&ls_offs));
    let recipes = Some(b.create_vector(&rec_offs));
    let decomposition = Some(b.create_vector(&dec_offs));
    let epuration = Some(b.create_vector(&ep_offs));
    let enchantments = Some(b.create_vector(&ench_offs));
    let refinement = Some(b.create_vector(&ref_offs));
    Ok(fb::CraftingCatalogueTable::create(
        b,
        &fb::CraftingCatalogueTableArgs {
            schema_version: src.schema_version,
            contract,
            recipe_files,
            special_files,
            equipment_enhancement_source: ee_src,
            life_skills,
            recipes,
            decomposition,
            epuration,
            enchantments,
            equipment_enhancement,
            refinement,
            sublimation,
            counts,
        },
    ))
}

