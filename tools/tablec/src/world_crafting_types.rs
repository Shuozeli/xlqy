//! Serde types for `items/crafting.json` and `items/enhancement_rules.json`.

use crate::common::SourceFileHashJson;
use crate::schema::xlqy_3::world_tables as fb;
use serde::Deserialize;
use std::collections::BTreeMap;


#[derive(Debug, Deserialize)]
pub(crate) struct PairedSourceJson {
    #[serde(default)]
    pub(crate) action: Option<u8>,
    pub(crate) operation: String,
    pub(crate) server: SourceFileHashJson,
    pub(crate) client: SourceFileHashJson,
    pub(crate) client_matches_server: bool,
    pub(crate) section_occurrences: u32,
    pub(crate) effective_sections: u32,
}

#[derive(Debug, Deserialize)]
pub(crate) struct CraftingSourcesJson {
    pub(crate) recipe_files: Vec<PairedSourceJson>,
    pub(crate) special_files: Vec<PairedSourceJson>,
    pub(crate) equipment_enhancement: PairedSourceJson,
}

#[derive(Debug, Deserialize)]
pub(crate) struct CraftContractJson {
    pub(crate) operation_order: Vec<String>,
    pub(crate) craft_container_slots: u32,
    pub(crate) craft_delay_seconds: u8,
    pub(crate) refinement_player_level_per_score: i32,
    pub(crate) life_skill_level_cap: u8,
    pub(crate) decomposition_roll_min: u32,
    pub(crate) decomposition_roll_max: u32,
    pub(crate) decomposition_comparison: String,
    pub(crate) epuration_roll_min: u32,
    pub(crate) epuration_roll_max: u32,
    pub(crate) epuration_comparison: String,
    pub(crate) equipment_enhancement_star_cap: u8,
}

#[derive(Debug, Deserialize)]
pub(crate) struct CraftCountsJson {
    pub(crate) operations: u32,
    pub(crate) life_skills: u32,
    pub(crate) recipe_section_occurrences: u32,
    pub(crate) recipes: u32,
    pub(crate) available_recipes: u32,
    pub(crate) decomposition_rules: u32,
    pub(crate) enchantment_rules: u32,
    pub(crate) equipment_enhancement_rules: u32,
    pub(crate) epuration_families: u32,
    pub(crate) refinement_families: u32,
    pub(crate) sublimation_families: u32,
    pub(crate) unavailable_recipe_outputs: u32,
    pub(crate) unavailable_materials: u32,
}

#[derive(Debug, Deserialize)]
pub(crate) struct ItemRefJson {
    pub(crate) item_name: String,
    pub(crate) item_id: String,
    pub(crate) available: bool,
    #[serde(default)]
    pub(crate) quantity: u16,
}

#[derive(Debug, Deserialize)]
pub(crate) struct RecipeJson {
    pub(crate) action: u8,
    pub(crate) operation: String,
    pub(crate) source_section: String,
    pub(crate) source_line: u32,
    pub(crate) output: ItemRefJson,
    pub(crate) required_skill: String,
    pub(crate) required_skill_level: u8,
    pub(crate) ingredients: Vec<ItemRefJson>,
    pub(crate) available: bool,
}

#[derive(Debug, Deserialize)]
pub(crate) struct DecompOutputJson {
    pub(crate) item_name: String,
    pub(crate) item_id: String,
    pub(crate) available: bool,
    pub(crate) quantity: u16,
    pub(crate) odds_out_of_10000: u32,
}

#[derive(Debug, Deserialize)]
pub(crate) struct DecompRuleJson {
    pub(crate) source_section: String,
    pub(crate) source_line: u32,
    pub(crate) input: ItemRefJson,
    pub(crate) outputs_in_roll_order: Vec<DecompOutputJson>,
    pub(crate) available: bool,
}

#[derive(Debug, Deserialize)]
pub(crate) struct EpurationJson {
    pub(crate) item_kind: String,
    pub(crate) source_section: String,
    pub(crate) source_line: u32,
    pub(crate) requirements_by_target_quality: BTreeMap<String, u16>,
    pub(crate) success_odds_percent: u32,
}

#[derive(Debug, Deserialize)]
pub(crate) struct EnchantmentJson {
    pub(crate) name: String,
    pub(crate) source_line: u32,
    pub(crate) required_player_level: u8,
    pub(crate) appearance_flag: u32,
    pub(crate) ingredients: Vec<ItemRefJson>,
    pub(crate) available: bool,
}

#[derive(Debug, Deserialize)]
pub(crate) struct EnhanceRuleJson {
    pub(crate) star: u8,
    pub(crate) gold_factor: i32,
    pub(crate) numen_factor: i32,
    pub(crate) gem_quantity: u16,
    pub(crate) success_percent: i32,
    pub(crate) failure_regress: u8,
}

#[derive(Debug, Deserialize)]
pub(crate) struct EquipEnhanceJson {
    pub(crate) class_limits: BTreeMap<String, u8>,
    pub(crate) rules_by_star: Vec<EnhanceRuleJson>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct RefinementJson {
    pub(crate) item_kind: String,
    pub(crate) source_section: String,
    pub(crate) source_line: u32,
    pub(crate) gold_by_target_score: BTreeMap<String, i32>,
    pub(crate) numen_by_target_score: BTreeMap<String, i32>,
    pub(crate) level_multipliers: BTreeMap<String, i32>,
    pub(crate) enchant_multipliers: BTreeMap<String, i32>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct SublimationJson {
    pub(crate) item_kind: String,
    pub(crate) source_section: String,
    pub(crate) source_line: u32,
    pub(crate) pet_level_by_target_score: BTreeMap<String, u8>,
    pub(crate) gold_by_target_score: BTreeMap<String, i32>,
    pub(crate) numen_by_target_score: BTreeMap<String, i32>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct LifeSkillJson {
    pub(crate) name: String,
    pub(crate) file_stem: String,
    pub(crate) function: i32,
    pub(crate) max_level: u8,
    pub(crate) craft_actions: Vec<u8>,
    pub(crate) source: SourceFileHashJson,
}

#[derive(Debug, Deserialize)]
pub(crate) struct CraftingFileJson {
    pub(crate) schema_version: u8,
    pub(crate) contract: CraftContractJson,
    pub(crate) sources: CraftingSourcesJson,
    pub(crate) life_skills: Vec<LifeSkillJson>,
    pub(crate) recipes: Vec<RecipeJson>,
    pub(crate) decomposition: Vec<DecompRuleJson>,
    pub(crate) epuration: Vec<EpurationJson>,
    pub(crate) enchantments: Vec<EnchantmentJson>,
    pub(crate) equipment_enhancement: EquipEnhanceJson,
    pub(crate) refinement: Vec<RefinementJson>,
    pub(crate) sublimation: SublimationJson,
    pub(crate) counts: CraftCountsJson,
}


pub(crate) fn enhance_record(r: &EnhanceRuleJson) -> fb::EquipmentEnhancementRuleRecord {
    fb::EquipmentEnhancementRuleRecord::new(
        r.star,
        r.failure_regress,
        r.gem_quantity,
        r.gold_factor,
        r.numen_factor,
        r.success_percent,
    )
}
