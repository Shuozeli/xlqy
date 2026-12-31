//! FlatBuffers decoder for the crafting catalogue.

use std::collections::HashMap;

use anyhow::{anyhow, Result};
use xlqy3_shared::world_tables_fb as fb;

pub(crate) use super::crafting_extras::{decode_enhancement_rules, decode_recipe_fixes};
use super::{opt_str, str_vec, verify};
use crate::crafting::{
    CraftContract, CraftRecipe, CraftingSources, DecompositionOutput, DecompositionRule,
    EnchantmentRule, EpurationRule, EquipmentEnhancement, EquipmentEnhancementRule, ItemReference,
    LifeSkillDefinition, PairedSource, QuantityReference, RecipeSource, RefinementRule,
    SourceCounts, SourceCraftingFile, SourceRecord, SublimationRule,
};

fn decode_source_rec(r: Option<fb::SourceFileHashTable<'_>>) -> SourceRecord {
    let Some(r) = r else {
        return SourceRecord {
            path: String::new(),
            sha256: String::new(),
        };
    };
    SourceRecord {
        path: opt_str(r.path()),
        sha256: opt_str(r.sha256()),
    }
}

fn decode_paired(p: fb::PairedCraftSourceTable<'_>) -> PairedSource {
    PairedSource {
        operation: opt_str(p.operation()),
        server: decode_source_rec(p.server()),
        client: decode_source_rec(p.client()),
        client_matches_server: p.client_matches_server(),
        section_occurrences: p.section_occurrences() as usize,
        effective_sections: p.effective_sections() as usize,
    }
}

fn decode_item_ref(r: Option<fb::CraftItemRefTable<'_>>) -> ItemReference {
    let Some(r) = r else {
        return ItemReference {
            item_name: String::new(),
            item_id: String::new(),
            available: false,
        };
    };
    ItemReference {
        item_name: opt_str(r.item_name()),
        item_id: opt_str(r.item_id()),
        available: r.available(),
    }
}

fn decode_qty_ref(r: Option<fb::CraftItemRefTable<'_>>) -> QuantityReference {
    let qty = r.map(|x| x.quantity()).unwrap_or(0);
    QuantityReference {
        item: decode_item_ref(r),
        quantity: qty,
    }
}

fn decode_qty_vec(
    v: Option<flatbuffers::Vector<'_, flatbuffers::ForwardsUOffset<fb::CraftItemRefTable<'_>>>>,
) -> Vec<QuantityReference> {
    v.map(|vec| vec.iter().map(|x| decode_qty_ref(Some(x))).collect())
        .unwrap_or_default()
}

fn kv_u16(
    v: Option<flatbuffers::Vector<'_, flatbuffers::ForwardsUOffset<fb::StringU16Kv<'_>>>>,
) -> HashMap<String, u16> {
    v.map(|vec| vec.iter().map(|kv| (opt_str(kv.key()), kv.value())).collect())
        .unwrap_or_default()
}

fn kv_u8(
    v: Option<flatbuffers::Vector<'_, flatbuffers::ForwardsUOffset<fb::StringU8Kv<'_>>>>,
) -> HashMap<String, u8> {
    v.map(|vec| vec.iter().map(|kv| (opt_str(kv.key()), kv.value())).collect())
        .unwrap_or_default()
}

fn kv_i32(
    v: Option<flatbuffers::Vector<'_, flatbuffers::ForwardsUOffset<fb::StringI32Kv<'_>>>>,
) -> HashMap<String, i32> {
    v.map(|vec| vec.iter().map(|kv| (opt_str(kv.key()), kv.value())).collect())
        .unwrap_or_default()
}

pub(super) fn decode_enh_rule(r: &fb::EquipmentEnhancementRuleRecord) -> EquipmentEnhancementRule {
    EquipmentEnhancementRule {
        star: r.star(),
        gold_factor: r.gold_factor(),
        numen_factor: r.numen_factor(),
        gem_quantity: r.gem_quantity(),
        success_percent: r.success_percent(),
        failure_regress: r.failure_regress(),
    }
}

pub(crate) fn decode_crafting(bytes: &[u8]) -> Result<SourceCraftingFile> {
    let root = verify(bytes)?;
    let t = root.crafting().ok_or_else(|| anyhow!("missing crafting"))?;
    let c = t.contract().ok_or_else(|| anyhow!("missing crafting.contract"))?;
    let cnt = t.counts().ok_or_else(|| anyhow!("missing crafting.counts"))?;
    let ee = t
        .equipment_enhancement()
        .ok_or_else(|| anyhow!("missing crafting.equipment_enhancement"))?;
    let sub = t
        .sublimation()
        .ok_or_else(|| anyhow!("missing crafting.sublimation"))?;
    let enh_src = t
        .equipment_enhancement_source()
        .ok_or_else(|| anyhow!("missing crafting.equipment_enhancement_source"))?;
    Ok(SourceCraftingFile {
        schema_version: t.schema_version(),
        contract: CraftContract {
            operation_order: str_vec(c.operation_order()),
            craft_container_slots: c.craft_container_slots() as usize,
            craft_delay_seconds: c.craft_delay_seconds(),
            refinement_player_level_per_score: c.refinement_player_level_per_score(),
            life_skill_level_cap: c.life_skill_level_cap(),
            decomposition_roll_min: c.decomposition_roll_min(),
            decomposition_roll_max: c.decomposition_roll_max(),
            decomposition_comparison: opt_str(c.decomposition_comparison()),
            epuration_roll_min: c.epuration_roll_min(),
            epuration_roll_max: c.epuration_roll_max(),
            epuration_comparison: opt_str(c.epuration_comparison()),
            equipment_enhancement_star_cap: c.equipment_enhancement_star_cap(),
        },
        sources: CraftingSources {
            recipe_files: t
                .recipe_files()
                .map(|v| {
                    v.iter()
                        .map(|p| RecipeSource {
                            action: p.action(),
                            operation: opt_str(p.operation()),
                            server: decode_source_rec(p.server()),
                            client: decode_source_rec(p.client()),
                            client_matches_server: p.client_matches_server(),
                            section_occurrences: p.section_occurrences() as usize,
                            effective_sections: p.effective_sections() as usize,
                        })
                        .collect()
                })
                .unwrap_or_default(),
            special_files: t
                .special_files()
                .map(|v| v.iter().map(decode_paired).collect())
                .unwrap_or_default(),
            equipment_enhancement: decode_paired(enh_src),
        },
        life_skills: t
            .life_skills()
            .map(|v| {
                v.iter()
                    .map(|l| LifeSkillDefinition {
                        name: opt_str(l.name()),
                        file_stem: opt_str(l.file_stem()),
                        function: l.function_code(),
                        max_level: l.max_level(),
                        craft_actions: l
                            .craft_actions()
                            .map(|a| a.iter().collect())
                            .unwrap_or_default(),
                        source: decode_source_rec(l.source()),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        recipes: t
            .recipes()
            .map(|v| {
                v.iter()
                    .map(|r| CraftRecipe {
                        action: r.action(),
                        operation: opt_str(r.operation()),
                        source_section: opt_str(r.source_section()),
                        source_line: r.source_line() as usize,
                        output: decode_qty_ref(r.output()),
                        required_skill: opt_str(r.required_skill()),
                        required_skill_level: r.required_skill_level(),
                        ingredients: decode_qty_vec(r.ingredients()),
                        available: r.available(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        decomposition: t
            .decomposition()
            .map(|v| {
                v.iter()
                    .map(|d| DecompositionRule {
                        source_section: opt_str(d.source_section()),
                        source_line: d.source_line() as usize,
                        input: decode_item_ref(d.input()),
                        outputs_in_roll_order: d
                            .outputs_in_roll_order()
                            .map(|ov| {
                                ov.iter()
                                    .map(|o| DecompositionOutput {
                                        item: ItemReference {
                                            item_name: opt_str(o.item_name()),
                                            item_id: opt_str(o.item_id()),
                                            available: o.available(),
                                        },
                                        quantity: o.quantity(),
                                        odds_out_of_10000: o.odds_out_of_10000(),
                                    })
                                    .collect()
                            })
                            .unwrap_or_default(),
                        available: d.available(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        epuration: t
            .epuration()
            .map(|v| {
                v.iter()
                    .map(|e| EpurationRule {
                        item_kind: opt_str(e.item_kind()),
                        source_section: opt_str(e.source_section()),
                        source_line: e.source_line() as usize,
                        requirements_by_target_quality: kv_u16(e.requirements_by_target_quality()),
                        success_odds_percent: e.success_odds_percent(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        enchantments: t
            .enchantments()
            .map(|v| {
                v.iter()
                    .map(|e| EnchantmentRule {
                        name: opt_str(e.name()),
                        source_line: e.source_line() as usize,
                        required_player_level: e.required_player_level(),
                        appearance_flag: e.appearance_flag(),
                        ingredients: decode_qty_vec(e.ingredients()),
                        available: e.available(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        equipment_enhancement: EquipmentEnhancement {
            class_limits: kv_u8(ee.class_limits()),
            rules_by_star: ee
                .rules_by_star()
                .map(|v| v.iter().map(decode_enh_rule).collect())
                .unwrap_or_default(),
        },
        refinement: t
            .refinement()
            .map(|v| {
                v.iter()
                    .map(|r| RefinementRule {
                        item_kind: opt_str(r.item_kind()),
                        source_section: opt_str(r.source_section()),
                        source_line: r.source_line() as usize,
                        gold_by_target_score: kv_i32(r.gold_by_target_score()),
                        numen_by_target_score: kv_i32(r.numen_by_target_score()),
                        level_multipliers: kv_i32(r.level_multipliers()),
                        enchant_multipliers: kv_i32(r.enchant_multipliers()),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        sublimation: SublimationRule {
            item_kind: opt_str(sub.item_kind()),
            source_section: opt_str(sub.source_section()),
            source_line: sub.source_line() as usize,
            pet_level_by_target_score: kv_u8(sub.pet_level_by_target_score()),
            gold_by_target_score: kv_i32(sub.gold_by_target_score()),
            numen_by_target_score: kv_i32(sub.numen_by_target_score()),
        },
        counts: SourceCounts {
            operations: cnt.operations() as usize,
            life_skills: cnt.life_skills() as usize,
            recipe_section_occurrences: cnt.recipe_section_occurrences() as usize,
            recipes: cnt.recipes() as usize,
            available_recipes: cnt.available_recipes() as usize,
            decomposition_rules: cnt.decomposition_rules() as usize,
            enchantment_rules: cnt.enchantment_rules() as usize,
            equipment_enhancement_rules: cnt.equipment_enhancement_rules() as usize,
            epuration_families: cnt.epuration_families() as usize,
            refinement_families: cnt.refinement_families() as usize,
            sublimation_families: cnt.sublimation_families() as usize,
            unavailable_recipe_outputs: cnt.unavailable_recipe_outputs() as usize,
            unavailable_materials: cnt.unavailable_materials() as usize,
        },
    })
}
