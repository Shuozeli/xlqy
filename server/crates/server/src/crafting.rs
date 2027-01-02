//! Authoritative source-backed life-skill and crafting transactions.
//!
//! The selected Windows server owns a persisted 32-slot `m_CombItem`, a
//! single cursor item, and twenty-one operations executed after a global
//! three-second timer.  Data comes from `data/items/crafting.json`; this file
//! owns transaction ordering, source roll boundaries, costs, and progression.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU8, Ordering};

use anyhow::{bail, Context, Result};
use rand::Rng;
use serde::Deserialize;
use xlqy3_shared::models::{CraftOperation, ItemContainer, ItemSlot, PlayerState, SkillEntry};
use xlqy3_shared::wu_xing::WuXing;

use crate::inventory::is_expired;
use crate::items::{ItemCatalogue, ItemDefinition};
use crate::task_ir::carried;

pub(crate) mod enhancement_rules;
pub(crate) mod recipe_fixes;

pub const SOURCE_OPERATION_COUNT: usize = 21;
pub const SOURCE_RECIPE_COUNT: usize = 375;
pub const SOURCE_DECOMPOSITION_COUNT: usize = 210;
pub const SOURCE_ENCHANTMENT_COUNT: usize = 19;
pub const SOURCE_EQUIPMENT_ENHANCEMENT_COUNT: usize = 20;
pub const SOURCE_EQUIPMENT_ENHANCEMENT_STAR_CAP: u8 = 16;
pub const SOURCE_CRAFT_SLOTS: usize = 32;
pub const SOURCE_CRAFT_DELAY_SECONDS: u8 = 3;
/// `C2sCraft.action` of the 强化 confirm OK (KmCombined::RealEnhanceItem),
/// appended after the 21 Combined operations 0..=20.
pub const ENHANCE_ACTION: u8 = 21;
/// Interaction id of the detached `\Talk\主角\强化.txt` run.
pub const ENHANCE_INTERACTION: &str = "source/equipment-enhance";
pub const SOURCE_CLASS_LEVEL: i32 = 3;
pub const SOURCE_LIFE_SKILL_CAP: u8 = 10;

const SOURCE_OPERATION_NAMES: [&str; SOURCE_OPERATION_COUNT] = [
    "造帽子",
    "造护腕",
    "造衣物",
    "制造鞋",
    "造武器",
    "烹饪",
    "酿酒",
    "制药",
    "炼丹",
    xlqy3_shared::tr!("合成"),
    xlqy3_shared::tr!("分解"),
    xlqy3_shared::tr!("精炼"),
    xlqy3_shared::tr!("镶嵌"),
    xlqy3_shared::tr!("认主"),
    xlqy3_shared::tr!("炼化"),
    xlqy3_shared::tr!("升华"),
    "复活",
    xlqy3_shared::tr!("驯化"),
    xlqy3_shared::tr!("修理"),
    xlqy3_shared::tr!("鉴定"),
    xlqy3_shared::tr!("销毁"),
];

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SourceRecord {
    pub(crate) path: String,
    pub(crate) sha256: String,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct PairedSource {
    pub(crate) operation: String,
    pub(crate) server: SourceRecord,
    pub(crate) client: SourceRecord,
    pub(crate) client_matches_server: bool,
    pub(crate) section_occurrences: usize,
    pub(crate) effective_sections: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct CraftingSources {
    pub(crate) recipe_files: Vec<RecipeSource>,
    pub(crate) special_files: Vec<PairedSource>,
    pub(crate) equipment_enhancement: PairedSource,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct RecipeSource {
    pub(crate) action: u8,
    pub(crate) operation: String,
    pub(crate) server: SourceRecord,
    pub(crate) client: SourceRecord,
    pub(crate) client_matches_server: bool,
    pub(crate) section_occurrences: usize,
    pub(crate) effective_sections: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct CraftContract {
    pub(crate) operation_order: Vec<String>,
    pub(crate) craft_container_slots: usize,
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

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SourceCounts {
    pub(crate) operations: usize,
    pub(crate) life_skills: usize,
    pub(crate) recipe_section_occurrences: usize,
    pub(crate) recipes: usize,
    pub(crate) available_recipes: usize,
    pub(crate) decomposition_rules: usize,
    pub(crate) enchantment_rules: usize,
    pub(crate) equipment_enhancement_rules: usize,
    pub(crate) epuration_families: usize,
    pub(crate) refinement_families: usize,
    pub(crate) sublimation_families: usize,
    pub(crate) unavailable_recipe_outputs: usize,
    pub(crate) unavailable_materials: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct ItemReference {
    pub(crate) item_name: String,
    pub(crate) item_id: String,
    pub(crate) available: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct QuantityReference {
    #[serde(flatten)]
    pub(crate) item: ItemReference,
    pub(crate) quantity: u16,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CraftRecipe {
    pub action: u8,
    pub operation: String,
    pub(crate) source_section: String,
    pub(crate) source_line: usize,
    pub(crate) output: QuantityReference,
    pub required_skill: String,
    pub required_skill_level: u8,
    pub(crate) ingredients: Vec<QuantityReference>,
    pub(crate) available: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct DecompositionOutput {
    #[serde(flatten)]
    pub(crate) item: ItemReference,
    pub(crate) quantity: u16,
    pub(crate) odds_out_of_10000: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct DecompositionRule {
    pub(crate) source_section: String,
    pub(crate) source_line: usize,
    pub(crate) input: ItemReference,
    pub(crate) outputs_in_roll_order: Vec<DecompositionOutput>,
    pub(crate) available: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct EpurationRule {
    pub(crate) item_kind: String,
    pub(crate) source_section: String,
    pub(crate) source_line: usize,
    pub(crate) requirements_by_target_quality: HashMap<String, u16>,
    pub(crate) success_odds_percent: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct EnchantmentRule {
    pub(crate) name: String,
    pub(crate) source_line: usize,
    pub(crate) required_player_level: u8,
    pub(crate) appearance_flag: u32,
    pub(crate) ingredients: Vec<QuantityReference>,
    pub(crate) available: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct EquipmentEnhancementRule {
    pub(crate) star: u8,
    pub(crate) gold_factor: i32,
    pub(crate) numen_factor: i32,
    pub(crate) gem_quantity: u16,
    pub(crate) success_percent: i32,
    pub(crate) failure_regress: u8,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct EquipmentEnhancement {
    pub(crate) class_limits: HashMap<String, u8>,
    pub(crate) rules_by_star: Vec<EquipmentEnhancementRule>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct RefinementRule {
    pub(crate) item_kind: String,
    pub(crate) source_section: String,
    pub(crate) source_line: usize,
    pub(crate) gold_by_target_score: HashMap<String, i32>,
    pub(crate) numen_by_target_score: HashMap<String, i32>,
    pub(crate) level_multipliers: HashMap<String, i32>,
    pub(crate) enchant_multipliers: HashMap<String, i32>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SublimationRule {
    pub(crate) item_kind: String,
    pub(crate) source_section: String,
    pub(crate) source_line: usize,
    pub(crate) pet_level_by_target_score: HashMap<String, u8>,
    pub(crate) gold_by_target_score: HashMap<String, i32>,
    pub(crate) numen_by_target_score: HashMap<String, i32>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct LifeSkillDefinition {
    pub(crate) name: String,
    pub(crate) file_stem: String,
    pub(crate) function: i32,
    pub(crate) max_level: u8,
    pub(crate) craft_actions: Vec<u8>,
    pub(crate) source: SourceRecord,
}

#[derive(Debug, Deserialize)]
pub(crate) struct SourceCraftingFile {
    pub(crate) schema_version: u8,
    pub(crate) contract: CraftContract,
    pub(crate) sources: CraftingSources,
    pub(crate) life_skills: Vec<LifeSkillDefinition>,
    pub(crate) recipes: Vec<CraftRecipe>,
    pub(crate) decomposition: Vec<DecompositionRule>,
    pub(crate) epuration: Vec<EpurationRule>,
    pub(crate) enchantments: Vec<EnchantmentRule>,
    pub(crate) equipment_enhancement: EquipmentEnhancement,
    pub(crate) refinement: Vec<RefinementRule>,
    pub(crate) sublimation: SublimationRule,
    pub(crate) counts: SourceCounts,
}

#[derive(Debug, Default)]
pub struct CraftingCatalogue {
    recipes: HashMap<(u8, String), CraftRecipe>,
    decomposition: HashMap<String, DecompositionRule>,
    epuration: HashMap<String, EpurationRule>,
    enchantments: HashMap<String, EnchantmentRule>,
    equipment_enhancement: Option<EquipmentEnhancement>,
    refinement: HashMap<String, RefinementRule>,
    sublimation: Option<SublimationRule>,
    // Validated at load (exactly 13 source life skills); read only by the
    // catalogue-count tests until a life-skill command consumes it.
    #[cfg_attr(not(test), allow(dead_code))]
    life_skills: HashMap<String, LifeSkillDefinition>,
    /// How far pets go (`crate::pet_rules`); it may change while the game runs.
    pet_star_limit: AtomicU8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CraftIngredientDefinition {
    pub item_id: String,
    pub item_name: String,
    pub quantity: u16,
    pub available: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CraftRecipeDefinition {
    pub action: u8,
    pub operation: String,
    pub recipe: String,
    pub output_item_id: String,
    pub output_item_name: String,
    pub output_quantity: u16,
    pub required_skill: String,
    pub required_skill_level: u8,
    pub ingredients: Vec<CraftIngredientDefinition>,
    pub available: bool,
}

impl CraftingCatalogue {
    /// How many stars a pet may be enhanced to. The class limits still count.
    pub fn pet_star_limit(&self) -> u8 {
        self.pet_star_limit.load(Ordering::Relaxed)
    }

    pub(crate) fn limit_pet_stars(&self, most: u8) {
        self.pet_star_limit.store(most, Ordering::Relaxed);
    }

    pub fn load(data_root: &Path, items: &ItemCatalogue) -> Result<Self> {
        let path = data_root.join(crate::world_tables_fbs::WORLD_TABLES_FILE);
        let raw = std::fs::read(&path)
            .with_context(|| format!("read crafting catalogue {}", path.display()))?;
        let source = crate::world_tables_fbs::crafting::decode_crafting(&raw)
            .with_context(|| format!("decode crafting catalogue {}", path.display()))?;
        validate_source(&source, items)?;
        let mut recipes: recipe_fixes::Recipes = source
            .recipes
            .into_iter()
            .map(|recipe| ((recipe.action, recipe.source_section.clone()), recipe))
            .collect();
        recipe_fixes::load(data_root, &mut recipes, items)?;
        if let Some(((_, name), _)) = recipes.iter().find(|(_, recipe)| !recipe.available) {
            bail!("crafting recipe '{name}' is still unavailable after the recipe fixes");
        }

        Ok(Self {
            recipes,
            decomposition: source
                .decomposition
                .into_iter()
                .map(|rule| (rule.source_section.clone(), rule))
                .collect(),
            epuration: source
                .epuration
                .into_iter()
                .map(|rule| (rule.item_kind.clone(), rule))
                .collect(),
            enchantments: source
                .enchantments
                .into_iter()
                .map(|rule| (rule.name.clone(), rule))
                .collect(),
            equipment_enhancement: Some(EquipmentEnhancement {
                rules_by_star: enhancement_rules::load(data_root)?,
                ..source.equipment_enhancement
            }),
            refinement: source
                .refinement
                .into_iter()
                .map(|rule| (rule.item_kind.clone(), rule))
                .collect(),
            sublimation: Some(source.sublimation),
            life_skills: source
                .life_skills
                .into_iter()
                .map(|skill| (skill.name.clone(), skill))
                .collect(),
            pet_star_limit: AtomicU8::new(SOURCE_EQUIPMENT_ENHANCEMENT_STAR_CAP),
        })
    }

    pub fn len(&self) -> usize {
        self.recipes.len()
            + self.decomposition.len()
            + self.enchantments.len()
            + self
                .equipment_enhancement
                .as_ref()
                .map_or(0, |rules| rules.rules_by_star.len())
            + self.epuration.len()
            + self.refinement.len()
            + usize::from(self.sublimation.is_some())
    }

    pub fn recipe(&self, action: u8, name: &str) -> Option<&CraftRecipe> {
        self.recipes.get(&(action, name.to_string()))
    }

    /// Stable one-shot projection for the FlatBuffers login catalogue.
    pub fn recipe_definitions(&self) -> Vec<CraftRecipeDefinition> {
        let mut rows = self
            .recipes
            .iter()
            .map(|((_, name), recipe)| CraftRecipeDefinition {
                action: recipe.action,
                operation: recipe.operation.clone(),
                recipe: name.clone(),
                output_item_id: recipe.output.item.item_id.clone(),
                output_item_name: recipe.output.item.item_name.clone(),
                output_quantity: recipe.output.quantity,
                required_skill: recipe.required_skill.clone(),
                required_skill_level: recipe.required_skill_level,
                ingredients: recipe
                    .ingredients
                    .iter()
                    .map(|ingredient| CraftIngredientDefinition {
                        item_id: ingredient.item.item_id.clone(),
                        item_name: ingredient.item.item_name.clone(),
                        quantity: ingredient.quantity,
                        available: ingredient.item.available,
                    })
                    .collect(),
                available: recipe.available && recipe.output.item.available,
            })
            .collect::<Vec<_>>();
        rows.sort_by(|left, right| {
            left.action
                .cmp(&right.action)
                .then_with(|| left.recipe.cmp(&right.recipe))
        });
        rows
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CraftOutcome {
    pub ok: bool,
    pub action: u8,
    pub recipe: String,
    pub output: String,
    pub quantity: u16,
    pub consumed: Vec<String>,
    pub reason: String,
    /// Medicine output when the source cursor was already occupied.
    pub floor_output: Option<ItemSlot>,
    pub skill_name: String,
    pub skill_level: u8,
    pub skill_exp: i32,
}

impl CraftOutcome {
    fn failed(operation: CraftOperation, recipe: &str, reason: &str) -> Self {
        Self {
            ok: false,
            action: operation as u8,
            recipe: recipe.to_string(),
            output: String::new(),
            quantity: 0,
            consumed: Vec::new(),
            reason: reason.to_string(),
            floor_output: None,
            skill_name: String::new(),
            skill_level: 0,
            skill_exp: 0,
        }
    }

    fn succeeded(operation: CraftOperation, recipe: &str, reason: &str) -> Self {
        let mut value = Self::failed(operation, recipe, reason);
        value.ok = true;
        value
    }

    fn push_consumed(&mut self, name: &str, quantity: u16) {
        self.consumed.push(format!("{name}×{quantity}"));
    }

    fn capture_skill(&mut self, skill: Option<&SkillEntry>) {
        if let Some(skill) = skill {
            self.skill_name = skill.name.clone();
            self.skill_level = skill.level;
            self.skill_exp = skill.exp;
        }
    }
}

/// Batch-4 赛季 reward: a failed 强化 consumes one and keeps the star.
pub(crate) const STAR_GUARD_ITEM: &str = "强化保护";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceEquipmentEnhancementOutcome {
    pub changed: bool,
    pub success: Option<bool>,
    pub item_name: String,
    pub star_before: u8,
    pub star_after: u8,
    pub gold_spent: u64,
    pub numen_spent: i32,
    pub gem_quantity: u16,
    pub luck_charm_consumed: bool,
    pub protection_charm_consumed: bool,
    /// 强化保护 (batch 4) kept the star of a failed attempt.
    pub star_guard_consumed: bool,
    pub messages: Vec<String>,
    pub audit_detail: Option<String>,
}

impl SourceEquipmentEnhancementOutcome {
    fn no_item() -> Self {
        Self {
            changed: false,
            success: None,
            item_name: String::new(),
            star_before: 0,
            star_after: 0,
            gold_spent: 0,
            numen_spent: 0,
            gem_quantity: 0,
            luck_charm_consumed: false,
            protection_charm_consumed: false,
            star_guard_consumed: false,
            messages: Vec::new(),
            audit_detail: None,
        }
    }

    fn rejected(item_name: String, star: u8, message: &str) -> Self {
        let mut value = Self::no_item();
        value.item_name = item_name;
        value.star_before = star;
        value.star_after = star;
        value.messages.push(message.to_string());
        value
    }
}

impl CraftingCatalogue {
    /// Execute `TMainForm::EnhanceSpcItem` for the first source craft-slot
    /// item, with the costs and chances from the enhancement rules table.
    pub fn enhance_source_equipment<R: Rng>(
        &self,
        player: &mut PlayerState,
        items: &ItemCatalogue,
        today: i32,
        rng: &mut R,
    ) -> Result<SourceEquipmentEnhancementOutcome> {
        let Some((craft_index, selected)) = first_craft_item(player) else {
            return Ok(SourceEquipmentEnhancementOutcome::no_item());
        };
        let selected = selected.clone();
        let definition = items
            .validate_slot(&selected)
            .context("EnhanceItem selected an invalid source item")?;
        let item_name = selected.name.clone();
        let star = selected.enchant;
        if !definition.kind.equipment {
            return Ok(SourceEquipmentEnhancementOutcome::rejected(
                item_name,
                star,
                xlqy3_shared::tr!("当前物品无法强化"),
            ));
        }

        let global_cap = if selected.kind == crate::item_commands::SOURCE_PET_KIND {
            self.pet_star_limit()
        } else {
            SOURCE_EQUIPMENT_ENHANCEMENT_STAR_CAP
        };
        if star >= global_cap {
            return Ok(SourceEquipmentEnhancementOutcome::rejected(
                item_name,
                star,
                xlqy3_shared::tr!("装备强化次数已经达到上限"),
            ));
        }
        // `m_Level` after `LoadItemData`: the catalogue level for equipment,
        // but for a pet the faith-adjusted pet level (never below 1), so a
        // pet whose catalogue level is 0 is still enhanceable.
        let item_level = source_enhancement_item_level(&selected, definition);
        if item_level == 0 || selected.item_class == 0 {
            return Ok(SourceEquipmentEnhancementOutcome::rejected(
                item_name,
                star,
                xlqy3_shared::tr!("零级装备和凡器装备不能强化"),
            ));
        }

        let rules = self
            .equipment_enhancement
            .as_ref()
            .context("equipment-enhancement rules are unavailable")?;
        let class_limit = rules
            .class_limits
            .get(&selected.item_class.to_string())
            .copied()
            .unwrap_or(0);
        if star >= class_limit {
            return Ok(SourceEquipmentEnhancementOutcome::rejected(
                item_name,
                star,
                xlqy3_shared::tr!("装备强化次数已经达到上限"),
            ));
        }
        let rule = rules
            .rules_by_star
            .get(usize::from(star))
            .filter(|rule| rule.star == star)
            .context("equipment-enhancement star rule is unavailable")?;

        const GEM: &str = "强化宝石";
        if carried::held(player, GEM, u64::from(rule.gem_quantity), today) == 0 {
            return Ok(SourceEquipmentEnhancementOutcome::rejected(
                item_name,
                star,
                xlqy3_shared::tr!("强化宝石数量不足"),
            ));
        }
        let (gold_cost, numen_cost) =
            enhancement_attempt_cost(rule, item_level, selected.item_class)?;
        if player.gold < gold_cost {
            return Ok(SourceEquipmentEnhancementOutcome::rejected(
                item_name,
                star,
                xlqy3_shared::tr!("强化所需金钱不足"),
            ));
        }
        if player.numen < numen_cost {
            return Ok(SourceEquipmentEnhancementOutcome::rejected(
                item_name,
                star,
                xlqy3_shared::tr!("强化所需元神不足"),
            ));
        }

        anyhow::ensure!(
            carried::take(player, GEM, rule.gem_quantity, today),
            "the enhancement gems are gone"
        );
        player.gold -= gold_cost;
        player.numen -= numen_cost;

        let luck_charm = carried::take(player, "强化幸运符", 1, today);
        let success_rate = rule.success_percent + if luck_charm { 10 } else { 0 };
        let rolled = rng.gen_range(1..=100) <= success_rate;
        // 强化保底 (decision 15): full pity points force a success.
        let pity =
            crate::equipment_progression::enhance_pity::guaranteed(&player.equipment_progress);
        let success = rolled || pity;
        let mut star_after = star;
        let mut messages = Vec::new();
        if pity && !rolled {
            messages
                .push(crate::equipment_progression::enhance_pity::GUARANTEED_MESSAGE.to_string());
        }
        let protection_charm_consumed;
        let mut star_guard_consumed = false;
        if success {
            star_after = star_after
                .saturating_add(1)
                .min(SOURCE_EQUIPMENT_ENHANCEMENT_STAR_CAP);
            messages.push(xlqy3_shared::tr!("恭喜你，强化成功！").to_string());
            protection_charm_consumed = false;
        } else {
            messages.push(xlqy3_shared::tr!("对不起，强化失败！").to_string());
            // 强化保护 (batch-4 赛季 reward, remake-only): a failed attempt
            // keeps its star. It is used before (and instead of) 强化灵符.
            if rule.failure_regress > 0 && carried::take(player, STAR_GUARD_ITEM, 1, today) {
                star_guard_consumed = true;
                protection_charm_consumed = false;
                messages.push(xlqy3_shared::tr!(fmt "使用1个『{STAR_GUARD_ITEM}』，本次强化不掉星。"));
            } else {
                star_after = star_after.saturating_sub(rule.failure_regress);
                // Remake fix (survey 2026-11-22): 强化灵符 only reduces a real
                // loss. The Windows host added a star after any failure that
                // found the charm, so a failed +0 (倒退 0) became +1.
                protection_charm_consumed =
                    rule.failure_regress > 0 && carried::take(player, "强化灵符", 1, today);
                if protection_charm_consumed {
                    star_after = star_after.saturating_add(1);
                    messages.push(xlqy3_shared::tr!("使用1张『强化灵符』，失败损失减少1步。").to_string());
                }
            }
        }
        crate::equipment_progression::enhance_pity::record(
            &mut player.equipment_progress,
            success,
            u32::try_from(rule.success_percent).unwrap_or(0),
        );
        if !success {
            messages.push(crate::equipment_progression::enhance_pity::status_message(
                &player.equipment_progress,
            ));
        }

        player.inventory.craft[craft_index]
            .as_mut()
            .expect("selected source craft item disappeared")
            .enchant = star_after;
        let outcome = SourceEquipmentEnhancementOutcome {
            changed: true,
            success: Some(success),
            item_name: item_name.clone(),
            star_before: star,
            star_after,
            gold_spent: gold_cost,
            numen_spent: numen_cost,
            gem_quantity: rule.gem_quantity,
            luck_charm_consumed: luck_charm,
            protection_charm_consumed,
            star_guard_consumed,
            messages,
            audit_detail: Some(xlqy3_shared::tr!(
                "强化{}，物品={},次数={}",
                if success { xlqy3_shared::tr!("成功") } else { xlqy3_shared::tr!("失败") },
                item_name,
                if success || star_guard_consumed {
                    star_after
                } else {
                    star.saturating_sub(rule.failure_regress)
                },
            )),
        };
        Ok(outcome)
    }
}

fn validate_source(source: &SourceCraftingFile, items: &ItemCatalogue) -> Result<()> {
    if source.schema_version != 1
        || source.contract.operation_order != SOURCE_OPERATION_NAMES.map(str::to_string).to_vec()
        || source.contract.craft_container_slots != SOURCE_CRAFT_SLOTS
        || source.contract.craft_delay_seconds != SOURCE_CRAFT_DELAY_SECONDS
        || source.contract.refinement_player_level_per_score != SOURCE_CLASS_LEVEL
        || source.contract.life_skill_level_cap != SOURCE_LIFE_SKILL_CAP
        || source.contract.decomposition_roll_min != 1
        || source.contract.decomposition_roll_max != 10_000
        || source.contract.decomposition_comparison != "roll < odds"
        || source.contract.epuration_roll_min != 1
        || source.contract.epuration_roll_max != 100
        || source.contract.epuration_comparison != "roll <= odds"
        || source.contract.equipment_enhancement_star_cap != SOURCE_EQUIPMENT_ENHANCEMENT_STAR_CAP
    {
        bail!("crafting catalogue contract differs from the selected Windows build");
    }
    let counts = &source.counts;
    if counts.operations != SOURCE_OPERATION_COUNT
        || counts.life_skills != 13
        || counts.recipe_section_occurrences != SOURCE_RECIPE_COUNT
        || counts.recipes != SOURCE_RECIPE_COUNT
        || counts.available_recipes != 367
        || counts.decomposition_rules != SOURCE_DECOMPOSITION_COUNT
        || counts.enchantment_rules != SOURCE_ENCHANTMENT_COUNT
        || counts.equipment_enhancement_rules != SOURCE_EQUIPMENT_ENHANCEMENT_COUNT
        || counts.epuration_families != 2
        || counts.refinement_families != 3
        || counts.sublimation_families != 1
        || counts.unavailable_recipe_outputs != 1
        || counts.unavailable_materials != 1
    {
        bail!("crafting catalogue selected-build counts are inconsistent");
    }
    if source.sources.recipe_files.len() != 10 || source.sources.special_files.len() != 5 {
        bail!("crafting catalogue source-file count is inconsistent");
    }
    for record in &source.sources.recipe_files {
        validate_paired_source(
            &record.operation,
            &record.server,
            &record.client,
            record.client_matches_server,
        )?;
        if usize::from(record.action) >= 10
            || record.operation != SOURCE_OPERATION_NAMES[usize::from(record.action)]
            || record.section_occurrences != record.effective_sections
        {
            bail!("crafting recipe source metadata is inconsistent");
        }
    }
    for record in &source.sources.special_files {
        validate_paired_source(
            &record.operation,
            &record.server,
            &record.client,
            record.client_matches_server,
        )?;
        if record.section_occurrences != record.effective_sections {
            bail!("crafting special source metadata is inconsistent");
        }
    }
    let enhancement_source = &source.sources.equipment_enhancement;
    if enhancement_source.operation != "装备强化"
        || enhancement_source.client_matches_server
        || enhancement_source.section_occurrences != 6
        || enhancement_source.effective_sections != 6
        || enhancement_source.server.sha256
            != "3533dbca5a2b9b6aa4e1f16d73d4e7cceb6a2d8f5a205d2aaa159a7e050bc8b1"
        || enhancement_source.client.sha256
            != "5f1e125d79d883aa1fdb3eec27855f4076f027a39c2f77a6ba6477212fbb0bbf"
        || enhancement_source.server.path != "Usr/GameServer/Item/强化.txt"
        || enhancement_source.client.path != "originalxlqy2/extracted_big/shop/Shop/物品/强化.txt"
    {
        bail!("equipment-enhancement source metadata is inconsistent");
    }
    if source.life_skills.len() != 13 {
        bail!("life-skill catalogue is incomplete");
    }
    for skill in &source.life_skills {
        if skill.name.is_empty()
            || skill.file_stem.is_empty()
            || !matches!(skill.function, 19 | 20)
            || skill.max_level != SOURCE_LIFE_SKILL_CAP
            || skill.source.path.is_empty()
            || skill.source.sha256.len() != 64
            || skill.craft_actions.iter().any(|action| *action > 8)
        {
            bail!("life-skill '{}' has invalid source metadata", skill.name);
        }
    }
    for recipe in &source.recipes {
        if recipe.action > 9
            || recipe.operation != SOURCE_OPERATION_NAMES[usize::from(recipe.action)]
            || recipe.source_line == 0
            || recipe.output.quantity != 1
            || recipe.ingredients.is_empty()
            || recipe.ingredients.iter().any(|row| row.quantity == 0)
        {
            bail!("crafting recipe '{}' is malformed", recipe.source_section);
        }
        validate_reference(&recipe.output.item, items)?;
        for ingredient in &recipe.ingredients {
            validate_reference(&ingredient.item, items)?;
        }
        let resolved =
            recipe.output.item.available && recipe.ingredients.iter().all(|row| row.item.available);
        if recipe.available != resolved {
            bail!(
                "crafting recipe '{}' availability is inconsistent",
                recipe.source_section
            );
        }
    }
    for rule in &source.decomposition {
        if rule.source_line == 0 || rule.outputs_in_roll_order.is_empty() {
            bail!("decomposition rule '{}' is malformed", rule.source_section);
        }
        validate_reference(&rule.input, items)?;
        for output in &rule.outputs_in_roll_order {
            validate_reference(&output.item, items)?;
            if output.quantity == 0 || output.odds_out_of_10000 > 10_000 {
                bail!(
                    "decomposition output '{}' is malformed",
                    output.item.item_name
                );
            }
        }
        if rule.available
            != (rule.input.available
                && rule
                    .outputs_in_roll_order
                    .iter()
                    .all(|row| row.item.available))
        {
            bail!(
                "decomposition rule '{}' availability is inconsistent",
                rule.source_section
            );
        }
    }
    for rule in &source.epuration {
        if !matches!(rule.item_kind.as_str(), "material" | "gem")
            || rule.source_section.is_empty()
            || rule.source_line == 0
            || rule.requirements_by_target_quality.len() != 4
            || rule.success_odds_percent > 100
        {
            bail!("epuration rule '{}' is malformed", rule.item_kind);
        }
    }
    for rule in &source.enchantments {
        if rule.name.is_empty()
            || rule.source_line == 0
            || rule.appearance_flag == 0
            || rule.ingredients.is_empty()
            || !rule.available
        {
            bail!("enchantment rule '{}' is malformed", rule.name);
        }
        for ingredient in &rule.ingredients {
            validate_reference(&ingredient.item, items)?;
        }
    }
    let enhancement = &source.equipment_enhancement;
    let expected_limits = [(0_u8, 0_u8), (1, 3), (2, 5), (3, 7), (4, 20)];
    if enhancement.class_limits.len() != expected_limits.len()
        || expected_limits
            .iter()
            .any(|(class, limit)| enhancement.class_limits.get(&class.to_string()) != Some(limit))
        || enhancement.rules_by_star.len() != SOURCE_EQUIPMENT_ENHANCEMENT_COUNT
    {
        bail!("equipment-enhancement rule table is incomplete");
    }
    for (star, rule) in enhancement.rules_by_star.iter().enumerate() {
        if usize::from(rule.star) != star
            || rule.gold_factor < 0
            || rule.numen_factor < 0
            || rule.gem_quantity == 0
            || !(0..=100).contains(&rule.success_percent)
            || rule.failure_regress > rule.star
        {
            bail!("equipment-enhancement rule {star} is malformed");
        }
    }
    for item_name in ["强化宝石", "强化幸运符", "强化灵符"] {
        if items.definition(item_name).is_none() {
            bail!("equipment-enhancement item '{item_name}' is unavailable");
        }
    }
    for rule in &source.refinement {
        if !matches!(rule.item_kind.as_str(), "material" | "gem" | "equipment")
            || rule.source_section.is_empty()
            || rule.source_line == 0
            || rule.gold_by_target_score.len() != 19
            || rule.numen_by_target_score.len() != 19
        {
            bail!("refinement rule '{}' is malformed", rule.item_kind);
        }
    }
    if source.sublimation.item_kind != "pet"
        || source.sublimation.source_section != "宠物"
        || source.sublimation.source_line == 0
        || source.sublimation.pet_level_by_target_score.len() != 19
        || source.sublimation.gold_by_target_score.len() != 19
        || source.sublimation.numen_by_target_score.len() != 19
    {
        bail!("sublimation rule is malformed");
    }
    Ok(())
}

fn validate_paired_source(
    operation: &str,
    server: &SourceRecord,
    client: &SourceRecord,
    matches: bool,
) -> Result<()> {
    if operation.is_empty()
        || !matches
        || server.sha256.len() != 64
        || server.sha256 != client.sha256
        || !server.path.starts_with("Usr/GameServer/Item/")
        || !client
            .path
            .starts_with("originalxlqy2/extracted_big/shop/Shop/物品/")
    {
        bail!("crafting source pair for '{operation}' is inconsistent");
    }
    Ok(())
}

fn validate_reference(reference: &ItemReference, items: &ItemCatalogue) -> Result<()> {
    match items.definition(&reference.item_name) {
        Some(definition) => {
            if !reference.available || reference.item_id != definition.id {
                bail!(
                    "crafting item reference '{}' is inconsistent",
                    reference.item_name
                );
            }
        }
        None => {
            if reference.available || !reference.item_id.is_empty() {
                bail!(
                    "unknown crafting item '{}' claims availability",
                    reference.item_name
                );
            }
        }
    }
    Ok(())
}

/// Deterministic `EnhanceSpcItem` (GameMain.cpp:20595) gold and numen of one
/// attempt: `factor × required level × m_Class`, paid whether it succeeds.
/// `KsItem::m_Level` as `EnhanceSpcItem` reads it (KsItem.cpp
/// `InitItemData`): the definition level, except that a pet's level is its
/// faith-adjusted pet level (`pets::source_item_level`).
fn source_enhancement_item_level(item: &ItemSlot, definition: &ItemDefinition) -> i32 {
    if item.kind == crate::item_commands::SOURCE_PET_KIND {
        crate::pets::source_item_level(item)
    } else {
        i32::from(definition.requirements.level)
    }
}

fn enhancement_attempt_cost(
    rule: &EquipmentEnhancementRule,
    item_level: i32,
    item_class: i32,
) -> Result<(u64, i32)> {
    let level = i64::from(item_level);
    let item_class = i64::from(item_class);
    let gold_cost = i64::from(rule.gold_factor)
        .checked_mul(level)
        .and_then(|value| value.checked_mul(item_class))
        .context("equipment-enhancement gold cost overflow")?;
    let gold_cost =
        u64::try_from(gold_cost).context("equipment-enhancement gold cost is negative")?;
    let numen_cost = i64::from(rule.numen_factor)
        .checked_mul(level)
        .and_then(|value| value.checked_mul(item_class))
        .context("equipment-enhancement numen cost overflow")?;
    let numen_cost =
        i32::try_from(numen_cost).context("equipment-enhancement numen cost outside i32")?;
    Ok((gold_cost, numen_cost))
}

/// The 强化 confirmation the original client builds before it runs the
/// enhancement (`KmCombined::EnhanceItem`, GameClient Combined.cpp:1299-1319).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceEnhancementPrompt {
    /// The step being attempted: `m_Star + 1`.
    pub step: u16,
    pub gem_quantity: u16,
    pub gold: u64,
    pub numen: i32,
    pub success_percent: i32,
    pub failure_regress: u8,
}

impl SourceEnhancementPrompt {
    /// `第%d步强化需要消耗：强化宝石%d颗；金钱%d两；元神%d个；成功概率%d％，若失败倒退%d步；确定开始强化吗？`
    pub fn sentence(&self) -> String {
        let Self {
            step,
            gem_quantity,
            gold,
            numen,
            success_percent,
            failure_regress,
        } = self;
        xlqy3_shared::tr!(
            fmt "第{step}步强化需要消耗：强化宝石{gem_quantity}颗；金钱{gold}两；元神{numen}个；成功概率{success_percent}％，若失败倒退{failure_regress}步；确定开始强化吗？"
        )
    }
}

/// 升华 is gone (owner, 2026-12-26); clients up to 3.0.2 still show its button.
pub(crate) fn sublimation_removed() -> &'static str {
    xlqy3_shared::tr!("宠物升华已经取消。去灵兽谷打兽魂石，可以提升宠物资质")
}

/// The 炼化 confirm the original client builds before it starts the
/// operation (`KmCombined::CheckRefine`, Combined.cpp:
/// 1187-1282), or its refusal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CostPrompt {
    /// `炼化%s需要金钱%d，元神%d。确定开始炼化吗？`
    Confirm(String),
    /// A refusal that stops before the confirm.
    Refuse(String),
}

impl CraftingCatalogue {
    /// One 分解.txt roll for `name` outside the 生活技能 box (一键分解 /
    /// 自动回收): `None` when the item has no available rule, `Some(None)`
    /// when no row won, as in [`decompose`].
    pub(crate) fn decomposition_roll<R: Rng + ?Sized>(
        &self,
        name: &str,
        rng: &mut R,
    ) -> Option<Option<(String, u16)>> {
        let rule = self.decomposition.get(name)?;
        let named_row_unavailable = rule
            .outputs_in_roll_order
            .iter()
            .any(|row| !row.item.available && !row.item.item_name.is_empty());
        if !rule.input.available || named_row_unavailable {
            return None;
        }
        for row in &rule.outputs_in_roll_order {
            let roll = rng.gen_range(1..=10_000);
            if row.item.available && roll < row.odds_out_of_10000 {
                return Some(Some((row.item.item_name.clone(), row.quantity)));
            }
        }
        Some(None)
    }

    /// Whether `name` has an available 分解.txt rule.
    pub(crate) fn decomposable(&self, name: &str) -> bool {
        self.decomposition.get(name).is_some_and(|rule| {
            rule.input.available
                && !rule
                    .outputs_in_roll_order
                    .iter()
                    .any(|row| !row.item.available && !row.item.item_name.is_empty())
        })
    }

    /// The cost confirm of 炼化 (14) for the first craft-slot
    /// item, or `None` for another action or an empty box (the original
    /// shows nothing). The costs are the ones `refine_item` charges; every
    /// other gate is checked when the operation runs.
    pub fn cost_prompt(
        &self,
        action: u8,
        player: &PlayerState,
        items: &ItemCatalogue,
    ) -> Option<CostPrompt> {
        let (_, item) = first_craft_item(player)?;
        let score = item.item_class * 5 + item.quality;
        match action {
            14 => {
                if score >= 20 {
                    return Some(CostPrompt::Refuse(
                        xlqy3_shared::tr!("此物品已经无法炼化").into(),
                    ));
                }
                let cost = items
                    .definition(&item.name)
                    .and_then(|definition| self.next_refinement_cost(definition, item));
                let Some((gold, numen)) = cost else {
                    return Some(CostPrompt::Refuse(xlqy3_shared::tr!("此物品无法炼化").into()));
                };
                // No price row for the target (score 19 → 20: 仙器极品 is the
                // last 炼化 step, 神器 only comes from drops). `refine_item`
                // would refuse the zero cost after the confirm; refuse first.
                if gold <= 0 || numen <= 0 {
                    return Some(CostPrompt::Refuse(
                        xlqy3_shared::tr!("此物品已炼化到仙器极品，不能再炼化").into(),
                    ));
                }
                let name = &item.name;
                Some(CostPrompt::Confirm(
                    xlqy3_shared::tr!(
                        fmt "炼化{name}需要金钱{gold}，元神{numen}。确定开始炼化吗？"
                    )
                    .into(),
                ))
            }
            15 => Some(CostPrompt::Refuse(sublimation_removed().into())),
            _ => None,
        }
    }

    /// The confirmation for the first craft-slot item, or `None` when the
    /// 生活技能 box is empty (EnhanceItem returns before ShowMessage). Like the
    /// original, it only reads the table: every gate (class, level, star cap,
    /// gem, gold and numen) is checked when the enhancement runs. A star with
    /// no table row uses the client ini defaults (`GetInt(..., 1/1000/500/0/0)`).
    pub fn enhance_source_equipment_prompt(
        &self,
        player: &PlayerState,
        items: &ItemCatalogue,
    ) -> Result<Option<SourceEnhancementPrompt>> {
        let Some((_, selected)) = first_craft_item(player) else {
            return Ok(None);
        };
        let definition = items
            .validate_slot(selected)
            .context("EnhanceItem selected an invalid source item")?;
        let star = selected.enchant;
        let rule = self
            .equipment_enhancement
            .as_ref()
            .and_then(|rules| rules.rules_by_star.get(usize::from(star)))
            .filter(|rule| rule.star == star)
            .cloned()
            .unwrap_or(EquipmentEnhancementRule {
                star,
                gold_factor: 1000,
                numen_factor: 500,
                gem_quantity: 1,
                success_percent: 0,
                failure_regress: 0,
            });
        let item_level = source_enhancement_item_level(selected, definition);
        let (gold, numen) = enhancement_attempt_cost(&rule, item_level, selected.item_class)?;
        Ok(Some(SourceEnhancementPrompt {
            step: u16::from(star) + 1,
            gem_quantity: rule.gem_quantity,
            gold,
            numen,
            success_percent: rule.success_percent,
            failure_regress: rule.failure_regress,
        }))
    }

    /// Gold and numen of the 强化 attempt that takes `item_class` equipment
    /// from `star` to `star + 1`, as `enhance_source_equipment` charges it.
    pub(crate) fn enhancement_attempt_cost(
        &self,
        definition: &ItemDefinition,
        item_class: i32,
        star: u8,
    ) -> Result<(u64, i32)> {
        let rule = self
            .equipment_enhancement
            .as_ref()
            .and_then(|rules| rules.rules_by_star.get(usize::from(star)))
            .filter(|rule| rule.star == star)
            .context("equipment-enhancement star rule is unavailable")?;
        enhancement_attempt_cost(rule, i32::from(definition.requirements.level), item_class)
    }

    // A material promotion can span two price rows. Quote and debit the
    // same total, and never skip a missing price at the end of the table.
    fn next_refinement_cost(
        &self,
        definition: &ItemDefinition,
        item: &ItemSlot,
    ) -> Option<(i32, i32)> {
        let score = item.item_class * 5 + item.quality;
        let mut total = (0_i32, 0_i32);
        for step in 1..=promotion_steps(item) {
            let (gold, numen) = self.refinement_step_cost(definition, item, score + step)?;
            if gold <= 0 || numen <= 0 {
                return Some((0, 0));
            }
            total.0 = total.0.checked_add(gold)?;
            total.1 = total.1.checked_add(numen)?;
        }
        Some(total)
    }

    /// Gold and numen of the 炼化 step to `target_score` (`m_Class × 5 +
    /// m_Quality`) for `item` read as `definition`, as `refine_item` charges
    /// it. `None` for items 炼化 does not accept.
    pub(crate) fn refinement_step_cost(
        &self,
        definition: &ItemDefinition,
        item: &ItemSlot,
        target_score: i32,
    ) -> Option<(i32, i32)> {
        let kind = refinement_kind(item.kind)?;
        let rule = self.refinement.get(kind)?;
        Some(refinement_cost(rule, definition, item, target_score))
    }
}

// Materials skip 中品 and 精品. Old stacks at either grade still need
// only their original final step. 极品 rolls into the next class as before.
fn promotion_steps(item: &ItemSlot) -> i32 {
    match (item.kind, item.quality) {
        (10, 0 | 2) => 2,
        _ => 1,
    }
}

fn refinement_kind(kind: u8) -> Option<&'static str> {
    match kind {
        10 => Some("material"),
        9 => Some("gem"),
        0..=6 => Some("equipment"),
        _ => None,
    }
}

fn refinement_cost(
    rule: &RefinementRule,
    definition: &ItemDefinition,
    item: &ItemSlot,
    target_score: i32,
) -> (i32, i32) {
    let key = target_score.to_string();
    let gold = source_cost(
        *rule.gold_by_target_score.get(&key).unwrap_or(&0),
        definition,
        item,
        &rule.level_multipliers,
        &rule.enchant_multipliers,
    );
    let numen = source_cost(
        *rule.numen_by_target_score.get(&key).unwrap_or(&0),
        definition,
        item,
        &rule.level_multipliers,
        &rule.enchant_multipliers,
    );
    (gold, numen)
}

fn source_honor_cost_multiplier(honor: i32) -> i32 {
    if honor >= 20 {
        10
    } else if honor >= 10 {
        5
    } else if honor >= 3 {
        2
    } else {
        1
    }
}

fn find_named_slot(
    slots: &xlqy3_shared::slot_pages::SlotPages,
    name: &str,
    quantity: u16,
) -> Option<usize> {
    slots.iter().position(|slot| {
        slot.as_ref()
            .is_some_and(|item| item.name == name && item.quantity >= quantity)
    })
}

fn consume_at(slots: &mut xlqy3_shared::slot_pages::SlotPages, index: usize, quantity: u16) {
    let item = slots[index].as_mut().expect("validated source item");
    item.quantity -= quantity;
    if item.quantity == 0 {
        slots[index] = None;
    }
}

pub(crate) fn consume_bag_at(
    inventory: &mut xlqy3_shared::models::Inventory,
    index: usize,
    quantity: u16,
) {
    let item = inventory.bag[index]
        .as_mut()
        .expect("validated source carry item");
    item.quantity -= quantity;
    if item.quantity == 0 {
        let source_instance_id = item.source_instance_id;
        inventory.bag[index] = None;
        inventory.note_source_item_removed(source_instance_id);
    }
}

fn consume_named(
    slots: &mut xlqy3_shared::slot_pages::SlotPages,
    name: &str,
    quantity: u16,
) -> bool {
    let Some(index) = find_named_slot(slots, name, quantity) else {
        return false;
    };
    consume_at(slots, index, quantity);
    true
}

/// `m_CombItem.GetHead()`: the earliest-inserted craft item, which is not
/// necessarily the lowest slot once a lower slot was freed and refilled.
fn first_craft_item(player: &PlayerState) -> Option<(usize, &ItemSlot)> {
    let index = player.inventory.first_craft_index()?;
    player.inventory.craft[index]
        .as_ref()
        .map(|item| (index, item))
}

/// `m_CombItem.AddTail(item)`: the item occupies the first free visual slot
/// but joins the end of the source list order.
fn insert_craft(player: &mut PlayerState, mut item: ItemSlot) -> bool {
    let Some(index) = player.inventory.craft.iter().position(Option::is_none) else {
        return false;
    };
    player.inventory.prepare_source_item_for_insert(&mut item);
    let source_instance_id = item.source_instance_id;
    player.inventory.craft[index] = Some(item);
    player
        .inventory
        .note_source_item_appended(ItemContainer::Craft, source_instance_id);
    true
}

fn source_appearance_flags<R: Rng>(item_class: i32, rng: &mut R) -> u32 {
    let mut flags = 0_u32;
    let mut set = |minimum, maximum| flags |= 1_u32 << rng.gen_range(minimum..=maximum);
    match item_class {
        0 => set(20, 22),
        1 => {
            set(0, 3);
            set(20, 22);
        }
        2 => {
            set(0, 3);
            set(20, 22);
            set(12, 14);
            set(16, 18);
        }
        3 => {
            set(0, 3);
            set(20, 22);
            set(12, 14);
            set(16, 18);
            set(8, 10);
        }
        4 => {
            set(0, 3);
            set(20, 22);
            set(12, 14);
            set(16, 18);
            set(8, 10);
            set(4, 6);
        }
        _ => {}
    }
    flags
}

fn refresh_wear(item: &mut ItemSlot, definition: &ItemDefinition, refill: bool) {
    let score = if item.kind >= 11 {
        0
    } else {
        item.item_class * 5 + item.quality
    };
    let mut wear_max = definition.stats.durability_max;
    wear_max = wear_max.saturating_add(score.saturating_mul(wear_max) / 10);
    if item.bound {
        wear_max = wear_max.saturating_add(wear_max / 10);
    }
    item.wear_max = wear_max;
    if refill {
        item.wear = wear_max;
    } else {
        item.wear = item.wear.min(wear_max);
    }
}

/// `pet_mount`: the 宠物资质 rules (`ItemCatalogue::pet_mount_rules`).
pub(crate) fn source_pet_life_max(
    item: &ItemSlot,
    definition: &ItemDefinition,
    pet_mount: Option<&crate::pet_mount::PetMountRules>,
) -> i32 {
    let mut life = definition.stats.life;
    life += i32::from(item.pet_level) * life * 10 / 100;
    let score = item.item_class * 5 + item.quality;
    life += score * life / 10;
    if item.bound {
        life += life / 10;
    }
    if item.item_class != 0 {
        life += life * item.item_class / 5;
    }
    if item.enchant > 0 {
        life = (life as f32 * 1.15_f32.powi(i32::from(item.enchant))) as i32;
    }
    // 宠物资质 (remake progression) raises the maximum the same way it raises
    // the live pet's derived life (`pet_mount::apply_item_bonus`).
    if item.pet_aptitude > 0 {
        if let Some(rules) = pet_mount {
            let pct = i64::from(rules.aptitude_bonus_pct(item.pet_aptitude));
            life = (i64::from(life) * (100 + pct) / 100).min(i64::from(i32::MAX)) as i32;
        }
    }
    life.max(0)
}

pub(crate) fn add_live_exp(skill: &mut SkillEntry, amount: i32) {
    if skill.level >= SOURCE_LIFE_SKILL_CAP {
        return;
    }
    let level = i32::from(skill.level) + 1;
    let maximum = 50 * level * level;
    if skill.exp < maximum {
        skill.exp = skill.exp.saturating_add(amount).min(maximum);
    }
}

fn execute_recipe<R: Rng>(
    operation: CraftOperation,
    recipe_name: &str,
    player: &mut PlayerState,
    catalogue: &CraftingCatalogue,
    items: &ItemCatalogue,
    rng: &mut R,
) -> CraftOutcome {
    let Some(recipe) = catalogue.recipe(operation as u8, recipe_name) else {
        return CraftOutcome::failed(operation, recipe_name, "unknown-recipe");
    };
    if !recipe.available {
        return CraftOutcome::failed(operation, recipe_name, "source-recipe-unavailable");
    }
    if player.inventory.craft.iter().flatten().count() >= SOURCE_CRAFT_SLOTS {
        return CraftOutcome::failed(operation, recipe_name, "craft-container-full");
    }

    if operation as u8 <= 8 {
        let Some(skill) = player
            .skills
            .iter()
            .find(|skill| skill.name == recipe.required_skill)
        else {
            return CraftOutcome::failed(operation, recipe_name, "life-skill-not-learned");
        };
        if skill.level < recipe.required_skill_level {
            // Combined.cpp:557 / 618: equipment and medicine have their own text.
            let reason = if operation as u8 <= 4 {
                "make-skill-level-too-low"
            } else {
                "medicine-skill-level-too-low"
            };
            return CraftOutcome::failed(operation, recipe_name, reason);
        }
    }

    if operation as u8 <= 4 {
        let mut score = 0_i32;
        let mut material_count = 0_i32;
        for ingredient in &recipe.ingredients {
            let Some(index) = find_named_slot(
                &player.inventory.craft,
                &ingredient.item.item_name,
                ingredient.quantity,
            ) else {
                // Combined.cpp:586: 缺少材料%s或数量不正确.
                let reason = format!("missing-material:{}", ingredient.item.item_name);
                return CraftOutcome::failed(operation, recipe_name, &reason);
            };
            let item = player.inventory.craft[index].as_ref().expect("found item");
            if item.item_class > 3 {
                return CraftOutcome::failed(operation, recipe_name, "artifact-material");
            }
            if item.kind == 10 {
                score += item.quality + item.item_class * 5;
                material_count += 1;
            }
        }
        let mut outcome = CraftOutcome::succeeded(operation, recipe_name, "made-equipment");
        for ingredient in &recipe.ingredients {
            consume_named(
                &mut player.inventory.craft,
                &ingredient.item.item_name,
                ingredient.quantity,
            );
            outcome.push_consumed(&ingredient.item.item_name, ingredient.quantity);
        }
        let average = score / material_count.max(1);
        // Equipment creation performs one explicit source Wu Xing roll after
        // loading the output template.  Starting with the deterministic
        // constructor avoids consuming an extra, invisible RNG value.
        let mut output = match items.new_slot(recipe_name, 1) {
            Ok(output) => output,
            Err(_) => return CraftOutcome::failed(operation, recipe_name, "invalid-output-item"),
        };
        output.item_class = average / 5;
        output.quality = average % 5;
        output.wu_xing = WuXing::from_u8(rng.gen_range(0_u8..=5) + 1);
        output.appearance_flags = source_appearance_flags(output.item_class, rng);
        let definition = items
            .definition(recipe_name)
            .expect("validated recipe output");
        refresh_wear(&mut output, definition, true);
        if !insert_craft(player, output) {
            return CraftOutcome::failed(operation, recipe_name, "craft-container-full");
        }
        outcome.output = recipe_name.to_string();
        outcome.quantity = 1;
        let live_exp = crate::source_flags::live_exp(
            player,
            (i32::from(recipe.required_skill_level) + 1) << 1,
        );
        if let Some(skill) = player
            .skills
            .iter_mut()
            .find(|skill| skill.name == recipe.required_skill)
        {
            if skill.level.saturating_sub(recipe.required_skill_level) < 2 {
                add_live_exp(skill, live_exp);
            }
            outcome.capture_skill(Some(skill));
        }
        return outcome;
    }

    if operation as u8 <= 8 {
        // `Medicine` consumes each material as it is found, even if a later
        // source row is absent. Preserve that non-atomic source ordering.
        let mut outcome = CraftOutcome::failed(operation, recipe_name, "missing-materials");
        let mut used = 0_usize;
        let mut first_missing = None;
        for ingredient in &recipe.ingredients {
            if consume_named(
                &mut player.inventory.craft,
                &ingredient.item.item_name,
                ingredient.quantity,
            ) {
                used += 1;
                outcome.push_consumed(&ingredient.item.item_name, ingredient.quantity);
            } else if first_missing.is_none() {
                first_missing = Some(ingredient.item.item_name.clone());
            }
        }
        if used != recipe.ingredients.len() {
            // Combined.cpp:642: 缺少材料%s或数量不正确.
            if let Some(name) = first_missing {
                outcome.reason = format!("missing-material:{name}");
            }
            return outcome;
        }
        let output = match items.new_slot(recipe_name, 1) {
            Ok(output) => output,
            Err(_) => return CraftOutcome::failed(operation, recipe_name, "invalid-output-item"),
        };
        outcome.ok = true;
        outcome.reason = "made-consumable".to_string();
        outcome.output = recipe_name.to_string();
        outcome.quantity = 1;
        if player.inventory.cursor.is_none() {
            crate::inventory::record_source_item_receipt(
                &mut player.inventory,
                &output.name,
                u64::from(output.quantity),
            );
            player.inventory.cursor = Some(output);
        } else {
            outcome.floor_output = Some(output);
        }
        let live_exp =
            crate::source_flags::live_exp(player, i32::from(recipe.required_skill_level) + 1);
        if let Some(skill) = player
            .skills
            .iter_mut()
            .find(|skill| skill.name == recipe.required_skill)
        {
            if skill.level.saturating_sub(recipe.required_skill_level) < 2 {
                add_live_exp(skill, live_exp);
            }
            outcome.capture_skill(Some(skill));
        }
        return outcome;
    }

    // Generic source combine has no learned-skill or level gate.
    for ingredient in &recipe.ingredients {
        if find_named_slot(
            &player.inventory.craft,
            &ingredient.item.item_name,
            ingredient.quantity,
        )
        .is_none()
        {
            // Combined.cpp:717: 没有%s或数量不正确.
            let reason = format!("missing-item:{}", ingredient.item.item_name);
            return CraftOutcome::failed(operation, recipe_name, &reason);
        }
    }
    let mut outcome = CraftOutcome::succeeded(operation, recipe_name, "combined");
    for ingredient in &recipe.ingredients {
        consume_named(
            &mut player.inventory.craft,
            &ingredient.item.item_name,
            ingredient.quantity,
        );
        outcome.push_consumed(&ingredient.item.item_name, ingredient.quantity);
    }
    let mut output = match items.new_slot(recipe_name, 1) {
        Ok(output) => output,
        Err(_) => return CraftOutcome::failed(operation, recipe_name, "invalid-output-item"),
    };
    if let Some(definition) = items.definition(recipe_name) {
        refresh_wear(&mut output, definition, true);
    }
    if !insert_craft(player, output) {
        return CraftOutcome::failed(operation, recipe_name, "craft-container-full");
    }
    outcome.output = recipe_name.to_string();
    outcome.quantity = 1;
    outcome
}

fn decompose<R: Rng>(
    operation: CraftOperation,
    player: &mut PlayerState,
    catalogue: &CraftingCatalogue,
    items: &ItemCatalogue,
    rng: &mut R,
) -> CraftOutcome {
    let mut outcome = CraftOutcome::failed(operation, "", "empty-craft-container");
    if player.inventory.craft.iter().flatten().count() >= SOURCE_CRAFT_SLOTS {
        outcome.reason = "craft-container-full".to_string();
        return outcome;
    }
    let Some((index, item)) = first_craft_item(player) else {
        return outcome;
    };
    if item.kind > 6 {
        outcome.reason = "equipment-only".to_string();
        return outcome;
    }
    if i32::from(player.level) < (item.item_class + 1) * 10 {
        // Combined.cpp:664: 主角等级太低无法分解.
        outcome.reason = "decompose-player-level-too-low".to_string();
        return outcome;
    }
    if item.expires_at_day != 0 {
        outcome.reason = "dated-equipment".to_string();
        return outcome;
    }
    if item.item_class > 3 {
        outcome.reason = "artifact-equipment".to_string();
        return outcome;
    }
    let input = item.clone();
    player.inventory.craft[index] = None;
    outcome.push_consumed(&input.name, input.quantity);
    let Some(rule) = catalogue.decomposition.get(&input.name) else {
        outcome.reason = "source-decomposition-rule-missing".to_string();
        return outcome;
    };
    // A row whose 材料N is empty (a duplicated key in 分解.txt) still draws
    // `GmRandom(1, 10000) < 机率N` with the default 机率 of 1, so it can never
    // win while the other rows keep rolling (GameMain.cpp:15022-15046).
    let named_row_unavailable = rule
        .outputs_in_roll_order
        .iter()
        .any(|row| !row.item.available && !row.item.item_name.is_empty());
    if !rule.input.available || named_row_unavailable {
        outcome.reason = "source-decomposition-rule-unavailable".to_string();
        return outcome;
    }
    outcome.ok = true;
    outcome.reason = "no-output-roll".to_string();
    for row in &rule.outputs_in_roll_order {
        let roll = rng.gen_range(1..=10_000);
        if row.item.available && roll < row.odds_out_of_10000 {
            let mut output = match items.new_slot(&row.item.item_name, row.quantity) {
                Ok(output) => output,
                Err(_) => {
                    outcome.ok = false;
                    outcome.reason = "invalid-output-item".to_string();
                    return outcome;
                }
            };
            output.item_class = input.item_class;
            output.quality = crate::items::produced_quality(output.kind, input.quality);
            if !insert_craft(player, output) {
                outcome.ok = false;
                outcome.reason = "craft-container-full".to_string();
                return outcome;
            }
            outcome.output = row.item.item_name.clone();
            outcome.quantity = row.quantity;
            outcome.reason = "decomposed".to_string();
            break;
        }
    }
    outcome
}

fn epurate<R: Rng>(
    operation: CraftOperation,
    player: &mut PlayerState,
    catalogue: &CraftingCatalogue,
    items: &ItemCatalogue,
    rng: &mut R,
) -> CraftOutcome {
    let Some((index, item)) = first_craft_item(player) else {
        return CraftOutcome::failed(operation, "", "empty-craft-container");
    };
    let input = item.clone();
    let mut outcome = CraftOutcome::failed(operation, &input.name, "epuration-failed");
    let kind = match input.kind {
        10 => "material",
        9 => "gem",
        _ => {
            outcome.reason = "item-cannot-be-epurated".to_string();
            return outcome;
        }
    };
    if input.quality >= 4 {
        outcome.reason = "maximum-quality".to_string();
        return outcome;
    }
    let rule = catalogue
        .epuration
        .get(kind)
        .expect("validated epuration family");
    let target_quality = input.quality + promotion_steps(&input);
    let Some(required) = (input.quality + 1..=target_quality).try_fold(1_u16, |n, grade| {
        let count = *rule.requirements_by_target_quality.get(&grade.to_string())?;
        n.checked_mul(count).filter(|&cost| cost > 0)
    }) else {
        outcome.reason = "source-epuration-cost-missing".to_string();
        return outcome;
    };
    if input.quantity < required {
        outcome.reason = "material-quantity-too-low".to_string();
        return outcome;
    }
    let remainder = input.quantity % required;
    if remainder != 0 && player.inventory.craft.iter().all(Option::is_some) {
        outcome.reason = "craft-container-full".to_string();
        return outcome;
    }
    if rng.gen_range(1..=100) <= rule.success_odds_percent {
        player.inventory.craft[index] = None;
        outcome.push_consumed(&input.name, input.quantity - remainder);
        let mut upgraded = items
            .new_slot(&input.name, input.quantity / required)
            .expect("validated epuration item");
        upgraded.quality = target_quality.min(4);
        upgraded.item_class = input.item_class;
        upgraded.expires_at_day = input.expires_at_day;
        upgraded.bound = input.bound;
        insert_craft(player, upgraded);
        if remainder != 0 {
            let mut remainder = items
                .new_slot(&input.name, remainder)
                .expect("validated epuration remainder");
            remainder.quality = input.quality;
            remainder.item_class = input.item_class;
            remainder.expires_at_day = input.expires_at_day;
            remainder.bound = input.bound;
            insert_craft(player, remainder);
        }
        outcome.ok = true;
        outcome.output = input.name;
        outcome.quantity = input.quantity / required;
        outcome.reason = "epurated".to_string();
    } else {
        consume_at(&mut player.inventory.craft, index, 1);
        outcome.push_consumed(&input.name, 1);
    }
    outcome
}

fn enchase(
    operation: CraftOperation,
    rule_name: &str,
    player: &mut PlayerState,
    catalogue: &CraftingCatalogue,
    items: &ItemCatalogue,
) -> CraftOutcome {
    let Some(rule) = catalogue.enchantments.get(rule_name) else {
        return CraftOutcome::failed(operation, rule_name, "unknown-enchantment");
    };
    let mut outcome = CraftOutcome::failed(operation, rule_name, "enchase-failed");
    if !rule.available {
        outcome.reason = "source-enchantment-unavailable".to_string();
        return outcome;
    }
    if player.level < rule.required_player_level {
        // Combined.cpp:796: 您的等级不够，无法做这类镶嵌.
        outcome.reason = "enchase-player-level-too-low".to_string();
        return outcome;
    }
    let Some(equipment_index) = player
        .inventory
        .craft
        .iter()
        .position(|slot| slot.as_ref().is_some_and(|item| item.kind <= 6))
    else {
        outcome.reason = "equipment-required".to_string();
        return outcome;
    };
    let equipment = player.inventory.craft[equipment_index]
        .as_ref()
        .expect("found equipment")
        .clone();
    let definition = items
        .definition(&equipment.name)
        .expect("validated equipment");
    let gem_max = if equipment.item_class != 0 {
        equipment.item_class * 2 + 1
    } else {
        definition.stats.gem_max
    };
    if gem_max < 1 {
        outcome.reason = "equipment-has-no-gem-slots".to_string();
        return outcome;
    }
    if equipment.item_class < 1 {
        outcome.reason = "ordinary-equipment".to_string();
        return outcome;
    }
    if i32::from(equipment.gem_count) == gem_max {
        outcome.reason = "gem-slots-full".to_string();
        return outcome;
    }
    if equipment.appearance_flags & rule.appearance_flag != 0 {
        outcome.reason = "attribute-already-present".to_string();
        return outcome;
    }

    let mut gem_count = 0_u16;
    for ingredient in &rule.ingredients {
        let Some(index) = find_named_slot(
            &player.inventory.craft,
            &ingredient.item.item_name,
            ingredient.quantity,
        ) else {
            // Combined.cpp:874: 没有%s或数量不正确.
            outcome.reason = format!("missing-item:{}", ingredient.item.item_name);
            return outcome;
        };
        let gem = player.inventory.craft[index].as_ref().expect("found gem");
        if gem.quality != equipment.quality {
            outcome.reason = "gem-quality-mismatch".to_string();
            return outcome;
        }
        if gem.item_class != equipment.item_class {
            outcome.reason = "gem-class-mismatch".to_string();
            return outcome;
        }
        gem_count = gem_count.saturating_add(ingredient.quantity);
        consume_at(&mut player.inventory.craft, index, ingredient.quantity);
        outcome.push_consumed(&ingredient.item.item_name, ingredient.quantity);
    }
    if gem_max - i32::from(equipment.gem_count) < i32::from(gem_count) {
        outcome.reason = "insufficient-gem-slots".to_string();
        return outcome;
    }
    let equipment = player.inventory.craft[equipment_index]
        .as_mut()
        .expect("equipment cannot be one of the gem rows");
    equipment.appearance_flags |= rule.appearance_flag;
    equipment.gem_count = equipment.gem_count.saturating_add(gem_count as u8);
    refresh_wear(equipment, definition, false);
    outcome.ok = true;
    outcome.output = equipment.name.clone();
    outcome.quantity = 1;
    outcome.reason = "enchased".to_string();
    outcome
}

fn bind_item(
    operation: CraftOperation,
    player: &mut PlayerState,
    items: &ItemCatalogue,
) -> CraftOutcome {
    let Some((index, item)) = first_craft_item(player) else {
        return CraftOutcome::succeeded(operation, "", "no-item");
    };
    let item_name = item.name.clone();
    if item.bound {
        return CraftOutcome::failed(operation, &item_name, "already-bound");
    }
    // KmCombined::Master (Combined.cpp:897-901): 生命太少不能滴血认主.
    if player.life < 100 {
        return CraftOutcome::failed(operation, &item_name, "bind-life-too-low");
    }
    let Some(token_index) = player
        .inventory
        .source_ordered_bag_indices()
        .into_iter()
        .find(|index| {
            player.inventory.bag[*index]
                .as_ref()
                .is_some_and(|item| item.name == "认主符" && item.quantity >= 1)
        })
    else {
        return CraftOutcome::failed(operation, &item_name, "binding-token-missing");
    };
    let item = player.inventory.craft[index].as_mut().expect("found item");
    item.bound = true;
    let definition = items.definition(&item.name).expect("validated item");
    refresh_wear(item, definition, false);
    consume_bag_at(&mut player.inventory, token_index, 1);
    let mut outcome = CraftOutcome::succeeded(operation, &item_name, "bound");
    outcome.output = item_name;
    outcome.quantity = 1;
    outcome.push_consumed("认主符", 1);
    outcome
}

fn source_cost(
    base: i32,
    definition: &ItemDefinition,
    item: &ItemSlot,
    level_multipliers: &HashMap<String, i32>,
    enchant_multipliers: &HashMap<String, i32>,
) -> i32 {
    let mut value = base;
    value = value.saturating_add(
        value.saturating_mul(
            *level_multipliers
                .get(&definition.requirements.level.to_string())
                .unwrap_or(&0),
        ),
    );
    value.saturating_add(
        value.saturating_mul(
            *enchant_multipliers
                .get(&item.enchant.to_string())
                .unwrap_or(&0),
        ),
    )
}

fn refine_item(
    operation: CraftOperation,
    player: &mut PlayerState,
    catalogue: &CraftingCatalogue,
    items: &ItemCatalogue,
) -> CraftOutcome {
    let Some((index, item)) = first_craft_item(player) else {
        return CraftOutcome::succeeded(operation, "", "no-item");
    };
    let input = item.clone();
    let mut outcome = CraftOutcome::failed(operation, &input.name, "refine-failed");
    // GameMain.cpp:15396-15417 (CombRefine) texts, one reason each.
    let score = input.item_class * 5 + input.quality;
    if score >= 20 {
        outcome.reason = "refine-maximum-quality".to_string();
        return outcome;
    }
    let target = score + promotion_steps(&input);
    let level = (target - 1) * SOURCE_CLASS_LEVEL;
    if i32::from(player.level) < level {
        outcome.reason = format!("refine-player-level-too-low:{level}");
        return outcome;
    }
    if input.quantity > 1 {
        outcome.reason = "refine-single-item-required".to_string();
        return outcome;
    }
    let definition = items.definition(&input.name).expect("validated item");
    let Some((gold, numen)) = catalogue.next_refinement_cost(definition, &input) else {
        outcome.reason = "item-cannot-be-refined".to_string();
        return outcome;
    };
    // GameMain.cpp:15443 / 15455 / 15458: gold, then numen, then a zero cost.
    if i128::from(player.gold) < i128::from(gold) {
        outcome.reason = "refine-insufficient-gold".to_string();
        return outcome;
    }
    if player.numen < numen {
        outcome.reason = "insufficient-numen".to_string();
        return outcome;
    }
    if gold <= 0 || numen <= 0 {
        outcome.reason = "source-refinement-cost-missing".to_string();
        return outcome;
    }
    let item = player.inventory.craft[index].as_mut().expect("found item");
    item.item_class = target / 5;
    item.quality = target % 5;
    refresh_wear(item, definition, false);
    player.gold -= gold as u64;
    player.numen -= numen;
    outcome.ok = true;
    outcome.output = input.name;
    outcome.quantity = 1;
    outcome.reason = "refined".to_string();
    outcome
}

fn revive_pets(
    operation: CraftOperation,
    player: &mut PlayerState,
    items: &ItemCatalogue,
) -> CraftOutcome {
    // KmCombined::Relive (Combined.cpp:1033-1046): 请放入要复活的宠物.
    if !player
        .inventory
        .craft
        .iter()
        .flatten()
        .any(|item| item.kind == 8 && item.pet_life == 0)
    {
        return CraftOutcome::failed(operation, "", "no-pet-to-revive");
    }
    let mut outcome = CraftOutcome::succeeded(operation, "", "pet-revive-complete");
    let mut changed = 0_u16;
    for slot in &mut player.inventory.craft {
        let Some(item) = slot.as_mut() else { continue };
        if item.kind != 8 || item.pet_life != 0 {
            continue;
        }
        // CombRelive (GameMain.cpp:15582) charges 2 + score per level; the
        // carried-pet merchant command RelivePet uses 1 + score instead.
        let cost = i32::from(item.pet_level)
            .saturating_mul(2 + item.quality + item.item_class * 5)
            .max(0) as u64;
        if player.gold < cost {
            outcome.reason = "insufficient-gold".to_string();
            break;
        }
        player.gold -= cost;
        let definition = items.definition(&item.name).expect("validated pet");
        item.pet_life = source_pet_life_max(item, definition, items.pet_mount_rules());
        changed += 1;
    }
    outcome.quantity = changed;
    outcome
}

fn tame_pets(operation: CraftOperation, player: &mut PlayerState) -> CraftOutcome {
    // KmCombined::Tame (Combined.cpp:1048-1066): the first pet that needs
    // taming must be alive, and there must be one.
    let first_tameable = player
        .inventory
        .source_ordered_craft_indices()
        .into_iter()
        .filter_map(|index| player.inventory.craft[index].as_ref())
        .find(|item| item.kind == 8 && item.pet_faith < 100);
    match first_tameable {
        None => return CraftOutcome::failed(operation, "", "no-pet-to-tame"),
        Some(pet) if pet.pet_life == 0 => {
            let name = pet.name.clone();
            return CraftOutcome::failed(operation, &name, "tame-dead-pet");
        }
        Some(_) => {}
    }
    let mut outcome = CraftOutcome::succeeded(operation, "", "pet-tame-complete");
    let mut changed = 0_u16;
    for slot in &mut player.inventory.craft {
        let Some(item) = slot.as_mut() else { continue };
        if item.kind != 8 || item.pet_faith >= 100 {
            continue;
        }
        let cost = if item.pet_faith > 50 {
            (item.pet_faith - 50).saturating_mul(100)
        } else {
            100
        }
        .max(0) as u64;
        if player.gold < cost {
            outcome.reason = "insufficient-gold".to_string();
            break;
        }
        player.gold -= cost;
        item.pet_faith += 1;
        changed += 1;
    }
    outcome.quantity = changed;
    outcome
}

fn repair_items(
    operation: CraftOperation,
    player: &mut PlayerState,
    items: &ItemCatalogue,
) -> CraftOutcome {
    // KmCombined::Repair (Combined.cpp:1068-1081): 您的物品无需修理.
    if !player
        .inventory
        .craft
        .iter()
        .flatten()
        .any(|item| item.wear < item.wear_max)
    {
        return CraftOutcome::failed(operation, "", "item-does-not-need-repair");
    }
    let mut outcome = CraftOutcome::succeeded(operation, "", "repair-complete");
    let multiplier = source_honor_cost_multiplier(player.honor_v2);
    let mut changed = 0_u16;
    for slot in &mut player.inventory.craft {
        let Some(item) = slot.as_mut() else { continue };
        if item.wear >= item.wear_max || item.wear_max <= 0 {
            continue;
        }
        let definition = items.definition(&item.name).expect("validated item");
        let mut cost = definition
            .economy
            .base_price
            .saturating_mul(item.wear_max - item.wear)
            / item.wear_max;
        cost = cost.saturating_add(cost.saturating_mul(item.item_class + 1));
        cost = cost.saturating_mul(multiplier).max(0);
        if player.gold < cost as u64 {
            outcome.reason = "insufficient-gold".to_string();
            break;
        }
        player.gold -= cost as u64;
        item.wear = item.wear_max;
        changed += 1;
    }
    outcome.quantity = changed;
    outcome
}

/// Both start and completion must refer to the sole confirmed stack. Never
/// fall through to whichever item now happens to head the craft list.
pub(crate) fn validate_destroy(player: &PlayerState, guard: u64) -> Result<(), &'static str> {
    if guard == 0 {
        return Err(crate::inventory::missing_discard_guard());
    }
    let mut stacks = player.inventory.craft.iter().flatten();
    if !stacks
        .next()
        .is_some_and(|item| item.discard_guard() == guard)
        || stacks.next().is_some()
    {
        return Err("stale-discard");
    }
    Ok(())
}

fn destroy_item(
    operation: CraftOperation,
    player: &mut PlayerState,
    today: i32,
    guard: u64,
) -> CraftOutcome {
    if player.item_lock {
        return CraftOutcome::failed(operation, "", "item-lock");
    }
    if let Err(reason) = validate_destroy(player, guard) {
        return CraftOutcome::failed(operation, "", reason);
    }
    let Some((index, item)) = first_craft_item(player) else {
        return CraftOutcome::failed(operation, "", "stale-discard");
    };
    let input = item.clone();
    if input.cash_shop && !is_expired(&input, today) {
        return CraftOutcome::failed(operation, &input.name, "cash-shop-item-not-expired");
    }
    player.inventory.craft[index] = None;
    player
        .inventory
        .note_source_item_removed(input.source_instance_id);
    let mut outcome = CraftOutcome::succeeded(operation, &input.name, "destroyed");
    outcome.push_consumed(&input.name, input.quantity);
    outcome
}

/// Execute one completed source timer operation. The caller owns persistence
/// and floor-item publication, and supplies RNG so tests can pin roll edges.
pub fn execute<R: Rng>(
    action: u8,
    recipe: &str,
    player: &mut PlayerState,
    catalogue: &CraftingCatalogue,
    items: &ItemCatalogue,
    today: i32,
    rng: &mut R,
) -> CraftOutcome {
    execute_guarded(action, recipe, player, catalogue, items, today, rng, 0)
}

pub(crate) fn execute_guarded<R: Rng>(
    action: u8,
    recipe: &str,
    player: &mut PlayerState,
    catalogue: &CraftingCatalogue,
    items: &ItemCatalogue,
    today: i32,
    rng: &mut R,
    discard_guard: u64,
) -> CraftOutcome {
    let Some(operation) = CraftOperation::from_u8(action) else {
        return CraftOutcome {
            ok: false,
            action,
            recipe: recipe.to_string(),
            output: String::new(),
            quantity: 0,
            consumed: Vec::new(),
            reason: "invalid-craft-operation".to_string(),
            floor_output: None,
            skill_name: String::new(),
            skill_level: 0,
            skill_exp: 0,
        };
    };
    if !player.inventory.has_source_geometry() {
        return CraftOutcome::failed(operation, recipe, "invalid-inventory-geometry");
    }
    // ITEM-05: CombItem refuses every life skill while the inventory is
    // locked (Combined.cpp:309-314); 销毁 keeps CombDestroy's own check.
    if player.item_lock && operation != CraftOperation::Destroy {
        return CraftOutcome::failed(operation, recipe, "item-lock-life-skill");
    }
    // Fail closed if a forged persisted slot bypassed ITEM-001 validation.
    if player
        .inventory
        .craft
        .iter()
        .flatten()
        .chain(player.inventory.cursor.iter())
        .any(|item| items.validate_slot(item).is_err())
    {
        return CraftOutcome::failed(operation, recipe, "invalid-source-item");
    }
    match operation {
        CraftOperation::MakeHat
        | CraftOperation::MakeBracer
        | CraftOperation::MakeClothes
        | CraftOperation::MakeShoes
        | CraftOperation::MakeWeapon
        | CraftOperation::Cook
        | CraftOperation::Brew
        | CraftOperation::MakeMedicine
        | CraftOperation::MakePill
        | CraftOperation::Combine => {
            execute_recipe(operation, recipe, player, catalogue, items, rng)
        }
        CraftOperation::Decompose => decompose(operation, player, catalogue, items, rng),
        CraftOperation::Epurate => epurate(operation, player, catalogue, items, rng),
        CraftOperation::Enchase => enchase(operation, recipe, player, catalogue, items),
        CraftOperation::Bind => bind_item(operation, player, items),
        CraftOperation::Refine => refine_item(operation, player, catalogue, items),
        // Pets grow in the dungeons (owner, 2026-12-26).
        CraftOperation::Sublime => CraftOutcome::failed(operation, "", "sublimation-removed"),
        CraftOperation::RevivePet => revive_pets(operation, player, items),
        CraftOperation::TamePet => tame_pets(operation, player),
        CraftOperation::Repair => repair_items(operation, player, items),
        // Nothing is ever unidentified (owner, 2026-12-26).
        CraftOperation::Identify => CraftOutcome::failed(operation, "", "item-already-identified"),
        CraftOperation::Destroy => destroy_item(operation, player, today, discard_guard),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::{rngs::StdRng, SeedableRng};

    fn data_dir() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
    }

    fn catalogues() -> (ItemCatalogue, CraftingCatalogue) {
        let items = ItemCatalogue::load(&data_dir()).expect("source items");
        let crafting = CraftingCatalogue::load(&data_dir(), &items).expect("source crafting");
        (items, crafting)
    }

    fn learned_player(skill: &str, level: u8) -> PlayerState {
        let mut player = PlayerState::default();
        player.level = 120;
        player.gold = 1_000_000;
        player.numen = 1_000_000;
        player.skills.push(SkillEntry {
            skill_id: String::new(),
            name: skill.to_string(),
            level,
            exp: 0,
            cooldown_ticks: 0,
        });
        player
    }

    fn put_material(
        player: &mut PlayerState,
        items: &ItemCatalogue,
        index: usize,
        name: &str,
        quantity: u16,
        class: i32,
        quality: i32,
    ) {
        let mut item = items.new_slot(name, quantity).expect("source material");
        item.item_class = class;
        item.quality = quality;
        player.inventory.craft[index] = Some(item);
    }

    #[test]
    fn manual_decomposition_uses_the_same_three_material_qualities() {
        let (items, crafting) = catalogues();
        let mut player = learned_player("", 0);
        put_material(&mut player, &items, 0, "金鳞刀", 1, 0, 1);
        let outcome = decompose(
            CraftOperation::Decompose,
            &mut player,
            &crafting,
            &items,
            &mut StdRng::seed_from_u64(7),
        );
        assert!(outcome.ok);
        let output = player.inventory.craft.iter().flatten().next().unwrap();
        assert_eq!((output.kind, output.item_class, output.quality), (10, 0, 2));
    }

    #[test]
    fn decomposition_with_an_empty_duplicated_row_still_rolls_the_named_rows() {
        // Arrange: 分解.txt 青龙刀 (line 523) writes 材料2 twice, leaving row 3
        // empty; Decompose still rolls 铅矿石 15% then 牛筋 40%.
        let (items, crafting) = catalogues();

        // Act
        let outputs = (0..200_u64)
            .map(|seed| {
                let mut player = learned_player("", 0);
                put_material(&mut player, &items, 0, "青龙刀", 1, 0, 0);
                let outcome = decompose(
                    CraftOperation::Decompose,
                    &mut player,
                    &crafting,
                    &items,
                    &mut StdRng::seed_from_u64(seed),
                );
                (outcome.ok, outcome.output)
            })
            .collect::<Vec<_>>();

        // Assert
        assert!(outputs.iter().all(|(ok, _)| *ok));
        assert!(outputs.iter().any(|(_, output)| output == "铅矿石"));
        assert!(outputs.iter().any(|(_, output)| output == "牛筋"));
    }

    #[test]
    fn selected_catalogue_loads_all_source_families() {
        let (_, crafting) = catalogues();
        assert_eq!(crafting.recipes.len(), 375);
        assert_eq!(crafting.decomposition.len(), 210);
        assert_eq!(crafting.enchantments.len(), 19);
        assert_eq!(crafting.life_skills.len(), 13);
        assert_eq!(
            crafting
                .equipment_enhancement
                .as_ref()
                .expect("source equipment enhancement")
                .rules_by_star
                .len(),
            usize::from(SOURCE_EQUIPMENT_ENHANCEMENT_STAR_CAP)
        );
        assert_eq!(crafting.len(), 626);
        let recipes = crafting.recipe_definitions();
        assert_eq!(recipes.len(), SOURCE_RECIPE_COUNT);
        assert!(recipes.windows(2).all(|pair| {
            (pair[0].action, pair[0].recipe.as_str()) <= (pair[1].action, pair[1].recipe.as_str())
        }));
        assert!(recipes.iter().all(|recipe| !recipe.operation.is_empty()
            && !recipe.recipe.is_empty()
            && !recipe.output_item_name.is_empty()));
    }

    #[test]
    fn pet_revival_and_taming_use_the_exact_windows_cost_edges() {
        let (items, crafting) = catalogues();
        let pet_name = items
            .definitions()
            .find(|definition| definition.kind.source_id == 8)
            .expect("source pet")
            .name
            .clone();
        let mut pet = items.new_slot(&pet_name, 1).expect("pet item");
        pet.pet_level = 3;
        pet.quality = 2;
        pet.item_class = 1;
        pet.pet_life = 0;
        pet.pet_faith = 50;

        // Selected `CombRelive`: level * (2 + quality + class * 5).
        let exact_revival_cost = 3 * (2 + 2 + 5);
        let mut player = PlayerState {
            gold: exact_revival_cost,
            ..PlayerState::default()
        };
        player.inventory.craft[0] = Some(pet);
        let mut rng = StdRng::seed_from_u64(1);
        let revived = execute(
            CraftOperation::RevivePet as u8,
            "",
            &mut player,
            &crafting,
            &items,
            20_000,
            &mut rng,
        );
        assert_eq!(revived.quantity, 1);
        assert_eq!(player.gold, 0);
        assert!(player.inventory.craft[0]
            .as_ref()
            .is_some_and(|pet| pet.pet_life
                == source_pet_life_max(
                    pet,
                    items.definition(&pet.name).expect("validated pet"),
                    Some(crate::pet_mount::test_rules_shared())
                )));

        // Selected `TamePet`: faith 50 and 51 both cost 100; the next point
        // costs 200. Each completed service invocation advances one point.
        player.gold = 400;
        for (expected_faith, expected_gold) in [(51, 300), (52, 200), (53, 0)] {
            let tamed = execute(
                CraftOperation::TamePet as u8,
                "",
                &mut player,
                &crafting,
                &items,
                20_000,
                &mut rng,
            );
            assert_eq!(tamed.quantity, 1);
            assert_eq!(
                player.inventory.craft[0]
                    .as_ref()
                    .expect("retained pet")
                    .pet_faith,
                expected_faith,
            );
            assert_eq!(player.gold, expected_gold);
        }
    }

    fn enhancement_player(
        items: &ItemCatalogue,
        item_name: &str,
        item_class: i32,
        star: u8,
    ) -> PlayerState {
        let mut player = PlayerState {
            name: "强化测试者".into(),
            gold: 1_000_000,
            numen: 1_000_000,
            ..PlayerState::default()
        };
        let mut equipment = items.new_slot(item_name, 1).expect("enhancement item");
        equipment.item_class = item_class;
        equipment.enchant = star;
        player.inventory.craft[0] = Some(equipment);
        player
    }

    fn put_carry(
        player: &mut PlayerState,
        items: &ItemCatalogue,
        index: usize,
        name: &str,
        quantity: u16,
    ) {
        player.inventory.bag[index] = Some(items.new_slot(name, quantity).expect("carry item"));
    }

    #[test]
    fn source_equipment_enhancement_rejects_in_windows_order_without_mutation() {
        let (items, crafting) = catalogues();
        let mut rng = StdRng::seed_from_u64(1);

        let cases = [
            (
                "暗龙冠",
                4,
                16,
                true,
                1_000_000,
                1_000_000,
                "装备强化次数已经达到上限",
            ),
            (
                "金鳞刀",
                1,
                0,
                true,
                1_000_000,
                1_000_000,
                "零级装备和凡器装备不能强化",
            ),
            (
                "暗龙冠",
                0,
                0,
                true,
                1_000_000,
                1_000_000,
                "零级装备和凡器装备不能强化",
            ),
            (
                "暗龙冠",
                1,
                3,
                true,
                1_000_000,
                1_000_000,
                "装备强化次数已经达到上限",
            ),
            (
                "暗龙冠",
                1,
                0,
                false,
                1_000_000,
                1_000_000,
                "强化宝石数量不足",
            ),
            ("暗龙冠", 1, 0, true, 59, 1_000_000, "强化所需金钱不足"),
            ("暗龙冠", 1, 0, true, 60, 1, "强化所需元神不足"),
        ];

        for (name, class, star, has_gem, gold, numen, message) in cases {
            let mut player = enhancement_player(&items, name, class, star);
            player.gold = gold;
            player.numen = numen;
            if has_gem {
                put_carry(&mut player, &items, 0, "强化宝石", 100);
            }
            put_carry(&mut player, &items, 1, "强化幸运符", 1);
            put_carry(&mut player, &items, 2, "强化灵符", 1);
            let checkpoint = player.clone();

            let outcome = crafting
                .enhance_source_equipment(&mut player, &items, 20_000, &mut rng)
                .expect("source rejection");

            assert!(!outcome.changed, "{name}/{class}/{star}");
            assert_eq!(outcome.success, None);
            assert_eq!(outcome.messages, [message]);
            assert_eq!(
                serde_json::to_value(&player).expect("serialize rejected player"),
                serde_json::to_value(&checkpoint).expect("serialize rejection checkpoint"),
                "{name}/{class}/{star}"
            );
        }
    }

    #[test]
    fn enhancement_refuses_a_gem_whatever_its_class() {
        // Arrange
        let (items, crafting) = catalogues();
        let mut player = enhancement_player(&items, "生命宝石", 1, 0);
        put_carry(&mut player, &items, 0, "强化宝石", 100);
        let mut rng = StdRng::seed_from_u64(1);

        // Act
        let outcome = crafting
            .enhance_source_equipment(&mut player, &items, 20_000, &mut rng)
            .unwrap();

        // Assert
        assert!(!outcome.changed);
        assert_eq!(outcome.messages, ["当前物品无法强化"]);
        assert_eq!(player.inventory.bag[0].as_ref().unwrap().quantity, 100);
        assert_eq!((player.gold, player.numen), (1_000_000, 1_000_000));
    }

    #[test]
    fn source_equipment_enhancement_success_consumes_costs_and_luck_charm() {
        let (items, crafting) = catalogues();
        let mut player = enhancement_player(&items, "暗龙冠", 1, 0);
        player.gold = 1_000;
        player.numen = 100;
        put_carry(&mut player, &items, 0, "强化宝石", 1);
        put_carry(&mut player, &items, 1, "强化幸运符", 1);
        put_carry(&mut player, &items, 2, "强化灵符", 1);
        let mut rng = StdRng::seed_from_u64(2);

        let outcome = crafting
            .enhance_source_equipment(&mut player, &items, 20_000, &mut rng)
            .expect("source enhancement success");

        assert!(outcome.changed);
        assert_eq!(outcome.success, Some(true));
        assert_eq!((outcome.star_before, outcome.star_after), (0, 1));
        assert_eq!((outcome.gold_spent, outcome.numen_spent), (60, 2));
        assert_eq!(outcome.gem_quantity, 1);
        assert!(outcome.luck_charm_consumed);
        assert!(!outcome.protection_charm_consumed);
        assert_eq!(outcome.messages, ["恭喜你，强化成功！"]);
        assert_eq!(
            outcome.audit_detail.as_deref(),
            Some("强化成功，物品=暗龙冠,次数=1")
        );
        assert_eq!((player.gold, player.numen), (940, 98));
        assert_eq!(player.inventory.craft[0].as_ref().unwrap().enchant, 1);
        assert!(player.inventory.bag[0].is_none());
        assert!(player.inventory.bag[1].is_none());
        assert_eq!(player.inventory.bag[2].as_ref().unwrap().name, "强化灵符");
    }

    fn enhancement_pet_player(
        items: &ItemCatalogue,
        item_class: i32,
        star: u8,
        pet_level: u8,
        pet_faith: i32,
    ) -> PlayerState {
        let mut player = enhancement_player(items, "雪刃虎", item_class, star);
        let pet = player.inventory.craft[0].as_mut().expect("enhancement pet");
        pet.pet_level = pet_level;
        pet.pet_faith = pet_faith;
        player
    }

    #[test]
    fn source_pet_enhancement_charges_faith_adjusted_pet_level() {
        // Arrange: catalogue level 0, pet level 80, faith 220 -> m_Level 10.
        let (items, crafting) = catalogues();
        assert_eq!(
            items.definition("雪刃虎").expect("pet").requirements.level,
            0
        );
        let mut player = enhancement_pet_player(&items, 4, 0, 80, 220);
        player.gold = 10_000;
        player.numen = 1_000;
        put_carry(&mut player, &items, 0, "强化宝石", 1);
        put_carry(&mut player, &items, 1, "强化幸运符", 1);
        let mut rng = StdRng::seed_from_u64(0);

        // Act: star 0 succeeds at 90% + 10% luck charm = 100%.
        let outcome = crafting
            .enhance_source_equipment(&mut player, &items, 20_000, &mut rng)
            .expect("source pet enhancement");

        // Assert: 强化金钱 30 × 10 × 4, 强化元神 1 × 10 × 4.
        assert_eq!(outcome.success, Some(true));
        assert_eq!((outcome.star_before, outcome.star_after), (0, 1));
        assert_eq!((outcome.gold_spent, outcome.numen_spent), (1_200, 40));
        assert_eq!((player.gold, player.numen), (8_800, 960));
        assert_eq!(player.inventory.craft[0].as_ref().unwrap().enchant, 1);
        assert!(player.inventory.bag[0].is_none());
    }

    #[test]
    fn source_pet_enhancement_uses_pet_level_when_faith_is_at_most_150() {
        // Arrange: faith 150 leaves m_Level at the pet level (30).
        let (items, crafting) = catalogues();
        let mut player = enhancement_pet_player(&items, 4, 10, 30, 150);
        player.gold = 1_000_000;
        player.numen = 1_000_000;
        put_carry(&mut player, &items, 0, "强化宝石", 15);
        let mut rng = StdRng::seed_from_u64(0);

        // Act
        let outcome = crafting
            .enhance_source_equipment(&mut player, &items, 20_000, &mut rng)
            .expect("source pet enhancement attempt");

        // Assert: star 10 costs 2 gems, 240 × 30 × 4 gold, 8 × 30 × 4 numen.
        assert!(outcome.changed);
        assert_eq!(outcome.gem_quantity, 2);
        assert_eq!((outcome.gold_spent, outcome.numen_spent), (28_800, 960));
    }

    #[test]
    fn source_pet_enhancement_rejects_common_pets_and_the_sixteen_star_cap() {
        // Arrange: a class-0 (凡兽) pet and a 16-star class-4 pet.
        let (items, crafting) = catalogues();
        let cases = [
            (0, 0, "零级装备和凡器装备不能强化"),
            (4, 16, "装备强化次数已经达到上限"),
        ];

        for (class, star, message) in cases {
            let mut player = enhancement_pet_player(&items, class, star, 80, 220);
            put_carry(&mut player, &items, 0, "强化宝石", 100);
            let checkpoint = player.clone();

            // Act
            let outcome = crafting
                .enhance_source_equipment(
                    &mut player,
                    &items,
                    20_000,
                    &mut StdRng::seed_from_u64(0),
                )
                .expect("source pet rejection");

            // Assert
            assert!(!outcome.changed, "{class}/{star}");
            assert_eq!(outcome.messages, [message]);
            assert_eq!(
                serde_json::to_value(&player).expect("serialize rejected player"),
                serde_json::to_value(&checkpoint).expect("serialize rejection checkpoint"),
            );
        }
    }

    #[test]
    fn full_enhancement_pity_turns_a_failed_roll_into_a_success() {
        // Arrange: a roll that fails a 70% star, with the pity points full.
        let (items, crafting) = catalogues();
        let mut player = enhancement_player(&items, "暗龙冠", 4, 3);
        player.gold = 10_000;
        player.numen = 1_000;
        player.equipment_progress.enhance_pity_points =
            crate::equipment_progression::enhance_pity::THRESHOLD;
        put_carry(&mut player, &items, 0, "强化宝石", 4);
        let seed = (0_u64..10_000)
            .find(|seed| StdRng::seed_from_u64(*seed).gen_range(1..=100) > 70)
            .expect("deterministic failure seed");

        // Act
        let outcome = crafting
            .enhance_source_equipment(
                &mut player,
                &items,
                20_000,
                &mut StdRng::seed_from_u64(seed),
            )
            .expect("guaranteed enhancement");

        // Assert
        assert_eq!(outcome.success, Some(true));
        assert_eq!((outcome.star_before, outcome.star_after), (3, 4));
        assert_eq!(
            outcome.messages,
            ["强化保底生效，本次强化必定成功", "恭喜你，强化成功！"]
        );
        assert_eq!(player.equipment_progress.enhance_pity_points, 0);
    }

    #[test]
    fn star_guard_keeps_the_star_of_a_failed_enhancement_before_the_charm() {
        // Arrange
        let (items, crafting) = catalogues();
        let mut player = enhancement_player(&items, "暗龙冠", 4, 3);
        player.gold = 10_000;
        player.numen = 1_000;
        put_carry(&mut player, &items, 0, "强化宝石", 4);
        put_carry(&mut player, &items, 1, "强化灵符", 1);
        put_carry(&mut player, &items, 2, STAR_GUARD_ITEM, 2);
        let seed = (0_u64..10_000)
            .find(|seed| {
                let mut rng = StdRng::seed_from_u64(*seed);
                rng.gen_range(1..=100) > 70
            })
            .expect("deterministic failure seed");

        // Act
        let outcome = crafting
            .enhance_source_equipment(
                &mut player,
                &items,
                20_000,
                &mut StdRng::seed_from_u64(seed),
            )
            .expect("guarded enhancement failure");

        // Assert
        assert_eq!(outcome.success, Some(false));
        assert_eq!((outcome.star_before, outcome.star_after), (3, 3));
        assert!(outcome.star_guard_consumed);
        assert!(!outcome.protection_charm_consumed);
        assert_eq!(outcome.messages[1], "使用1个『强化保护』，本次强化不掉星。");
        let carried = |name: &str| -> u16 {
            player
                .inventory
                .bag
                .iter()
                .flatten()
                .filter(|slot| slot.name == name)
                .map(|slot| slot.quantity)
                .sum()
        };
        assert_eq!(carried(STAR_GUARD_ITEM), 1);
        assert_eq!(carried("强化灵符"), 1);
        assert_eq!(
            outcome.audit_detail.as_deref(),
            Some("强化失败，物品=暗龙冠,次数=3")
        );
    }

    #[test]
    fn source_equipment_enhancement_failure_logs_before_protection_recovery() {
        let (items, crafting) = catalogues();
        let mut player = enhancement_player(&items, "暗龙冠", 4, 3);
        player.gold = 10_000;
        player.numen = 1_000;
        put_carry(&mut player, &items, 0, "强化宝石", 1);
        put_carry(&mut player, &items, 1, "强化灵符", 1);
        let seed = (0_u64..10_000)
            .find(|seed| {
                let mut rng = StdRng::seed_from_u64(*seed);
                rng.gen_range(1..=100) > 70
            })
            .expect("deterministic failure seed");
        let mut rng = StdRng::seed_from_u64(seed);

        let outcome = crafting
            .enhance_source_equipment(&mut player, &items, 20_000, &mut rng)
            .expect("source enhancement failure");

        assert_eq!(outcome.success, Some(false));
        assert_eq!((outcome.star_before, outcome.star_after), (3, 1));
        assert_eq!((outcome.gold_spent, outcome.numen_spent), (960, 32));
        assert!(!outcome.luck_charm_consumed);
        assert!(outcome.protection_charm_consumed);
        assert_eq!(
            outcome.messages,
            [
                "对不起，强化失败！",
                "使用1张『强化灵符』，失败损失减少1步。",
                "强化保底：70/200（满了下一次强化必定成功）",
            ]
        );
        assert_eq!(player.equipment_progress.enhance_pity_points, 70);
        assert_eq!(
            outcome.audit_detail.as_deref(),
            Some("强化失败，物品=暗龙冠,次数=0")
        );
        assert_eq!((player.gold, player.numen), (9_040, 968));
        assert_eq!(player.inventory.craft[0].as_ref().unwrap().enchant, 1);
        assert!(player.inventory.bag[0].is_none());
        assert!(player.inventory.bag[1].is_none());
    }

    /// First seed whose single `GmRandom(1, 100)` roll satisfies `accept`.
    fn enhancement_seed(accept: impl Fn(i32) -> bool) -> u64 {
        (0_u64..10_000)
            .find(|seed| accept(StdRng::seed_from_u64(*seed).gen_range(1..=100)))
            .expect("deterministic enhancement seed")
    }

    fn artifact_at_star(items: &ItemCatalogue, star: u8) -> PlayerState {
        let mut player = enhancement_player(items, "暗龙冠", 4, star);
        player.gold = 1_000_000_000;
        player.numen = 1_000_000_000;
        put_carry(&mut player, items, 0, "强化宝石", 100);
        player
    }

    #[test]
    fn source_equipment_enhancement_luck_charm_adds_ten_percent() {
        // Arrange: star 15 succeeds on roll <= 40, or <= 50 with 强化幸运符.
        let (items, crafting) = catalogues();
        let seed = enhancement_seed(|roll| (41..=50).contains(&roll));
        let mut lucky = artifact_at_star(&items, 15);
        put_carry(&mut lucky, &items, 1, "强化幸运符", 1);
        let mut plain = artifact_at_star(&items, 15);

        // Act
        let with_charm = crafting
            .enhance_source_equipment(&mut lucky, &items, 20_000, &mut StdRng::seed_from_u64(seed))
            .expect("lucky enhancement");
        let without_charm = crafting
            .enhance_source_equipment(&mut plain, &items, 20_000, &mut StdRng::seed_from_u64(seed))
            .expect("plain enhancement");

        // Assert
        assert_eq!(with_charm.success, Some(true));
        assert_eq!(with_charm.star_after, 16);
        assert!(with_charm.luck_charm_consumed);
        assert_eq!(with_charm.gem_quantity, 7);
        assert_eq!(lucky.inventory.bag[0].as_ref().unwrap().quantity, 93);
        assert_eq!(without_charm.success, Some(false));
        assert_eq!(without_charm.star_after, 14, "star 15 loses one");
    }

    /// The gems of a 15-star artifact in stacks of `gems`: units, 认主 and
    /// last day.
    fn artifact_with_gems(items: &ItemCatalogue, gems: &[(u16, bool, i32)]) -> PlayerState {
        let mut player = artifact_at_star(items, 15);
        for (index, (quantity, bound, expires_at_day)) in gems.iter().enumerate() {
            put_carry(&mut player, items, index, "强化宝石", *quantity);
            let gem = player.inventory.bag[index].as_mut().unwrap();
            gem.bound = *bound;
            gem.expires_at_day = *expires_at_day;
        }
        player.inventory.normalize_source_item_order();
        player
    }

    #[test]
    fn an_enhancement_takes_its_gems_from_all_stacks() {
        // Arrange
        let (items, crafting) = catalogues();
        let gems = [
            (4, false, 0),
            (3, true, 0),
            (2, false, 30_000),
            (1, false, 19_999),
        ];
        let mut player = artifact_with_gems(&items, &gems);

        // Act
        let outcome = crafting
            .enhance_source_equipment(&mut player, &items, 20_000, &mut StdRng::seed_from_u64(0))
            .expect("enhancement");

        // Assert
        assert!(outcome.changed);
        assert_eq!(outcome.gem_quantity, 7);
        let left: Vec<_> = player.inventory.bag.iter().flatten().collect();
        let left: Vec<_> = left.iter().map(|gem| (gem.quantity, gem.bound)).collect();
        assert_eq!(left, [(2, false), (1, false)], "the last one is expired");
    }

    #[test]
    fn too_few_gems_in_all_stacks_are_refused_and_stay() {
        // Arrange
        let (items, crafting) = catalogues();
        let gems = [(4, false, 0), (2, true, 0), (1, false, 19_999)];
        let mut player = artifact_with_gems(&items, &gems);
        let before = serde_json::to_value(&player).unwrap();

        // Act
        let outcome = crafting
            .enhance_source_equipment(&mut player, &items, 20_000, &mut StdRng::seed_from_u64(0))
            .expect("refusal");

        // Assert
        assert!(!outcome.changed);
        assert_eq!(outcome.messages, ["强化宝石数量不足"]);
        assert_eq!(serde_json::to_value(&player).unwrap(), before);
    }

    #[test]
    fn source_equipment_enhancement_stops_at_the_global_star_cap() {
        // Arrange: class four allows 20 in 强化次数, but EnhanceSpcItem caps at 16.
        let (items, crafting) = catalogues();
        let mut player = artifact_at_star(&items, 16);
        let checkpoint = player.clone();

        // Act
        let outcome = crafting
            .enhance_source_equipment(&mut player, &items, 20_000, &mut StdRng::seed_from_u64(0))
            .expect("capped enhancement");

        // Assert
        assert!(!outcome.changed);
        assert_eq!(outcome.messages, ["装备强化次数已经达到上限"]);
        assert_eq!(
            serde_json::to_value(&player).expect("serialize capped player"),
            serde_json::to_value(&checkpoint).expect("serialize cap checkpoint"),
        );
    }

    #[test]
    fn source_equipment_enhancement_star_zero_failure_keeps_the_charm_and_the_star() {
        // Arrange: 失败倒退 0=0. The Windows host incremented after any
        // failure that found 强化灵符 (a failed +0 became +1); the remake
        // uses the charm only when the failure loses a star.
        let (items, crafting) = catalogues();
        let seed = enhancement_seed(|roll| roll > 90);
        let mut player = artifact_at_star(&items, 0);
        put_carry(&mut player, &items, 1, "强化灵符", 1);

        // Act
        let outcome = crafting
            .enhance_source_equipment(
                &mut player,
                &items,
                20_000,
                &mut StdRng::seed_from_u64(seed),
            )
            .expect("star-zero failure");

        // Assert
        assert_eq!(outcome.success, Some(false));
        assert!(!outcome.protection_charm_consumed);
        assert_eq!((outcome.star_before, outcome.star_after), (0, 0));
        assert_eq!(player.inventory.craft[0].as_ref().unwrap().enchant, 0);
        assert_eq!(player.inventory.bag[1].as_ref().unwrap().name, "强化灵符");
    }

    #[test]
    fn upgrade_and_enhancement_gems_combine_ten_to_one() {
        // Arrange: 合成.txt:538-566.
        let (items, crafting) = catalogues();
        let chain = [
            ("破碎升级宝石", "普通升级宝石"),
            ("普通升级宝石", "精致升级宝石"),
            ("精致升级宝石", "无瑕升级宝石"),
            ("无瑕升级宝石", "完美升级宝石"),
            ("强化宝石碎片", "强化宝石"),
        ];
        for (input, output) in chain {
            let mut player = PlayerState::default();
            player.inventory.craft[0] = Some(items.new_slot(input, 12).expect("gem input"));

            // Act
            let outcome = execute(
                CraftOperation::Combine as u8,
                output,
                &mut player,
                &crafting,
                &items,
                20_000,
                &mut StdRng::seed_from_u64(0),
            );

            // Assert
            assert!(outcome.ok, "{input} -> {output}: {}", outcome.reason);
            assert_eq!(outcome.consumed, [format!("{input}×10")]);
            assert_eq!(player.inventory.craft[0].as_ref().unwrap().quantity, 2);
            let made = player.inventory.craft[1].as_ref().expect("combined gem");
            assert_eq!((made.name.as_str(), made.quantity), (output, 1));
        }
    }

    #[test]
    fn upgrade_gem_combine_rejects_nine_without_consuming() {
        // Arrange
        let (items, crafting) = catalogues();
        let mut player = PlayerState::default();
        player.inventory.craft[0] = Some(items.new_slot("无瑕升级宝石", 9).expect("gem input"));

        // Act
        let outcome = execute(
            CraftOperation::Combine as u8,
            "完美升级宝石",
            &mut player,
            &crafting,
            &items,
            20_000,
            &mut StdRng::seed_from_u64(0),
        );

        // Assert
        assert!(!outcome.ok);
        assert_eq!(outcome.reason, "missing-item:无瑕升级宝石");
        assert_eq!(player.inventory.craft[0].as_ref().unwrap().quantity, 9);
        assert!(player.inventory.craft[1].is_none());
    }

    #[test]
    fn equipment_recipe_uses_craft_container_quality_and_progress() {
        let (items, crafting) = catalogues();
        let recipe = crafting.recipe(4, "金鳞刀").expect("weapon recipe").clone();
        let mut player = learned_player("造武器", 0);
        for (index, ingredient) in recipe.ingredients.iter().enumerate() {
            put_material(
                &mut player,
                &items,
                index,
                &ingredient.item.item_name,
                ingredient.quantity,
                if index == 0 { 1 } else { 0 },
                if index == 0 { 2 } else { 0 },
            );
        }
        let mut rng = StdRng::seed_from_u64(4);
        let outcome = execute(
            4,
            "金鳞刀",
            &mut player,
            &crafting,
            &items,
            20_000,
            &mut rng,
        );
        assert!(outcome.ok, "{}", outcome.reason);
        let output = player
            .inventory
            .craft
            .iter()
            .flatten()
            .find(|item| item.name == "金鳞刀")
            .expect("crafted weapon");
        assert!(output.appearance_flags != 0);
        assert!(output.wear_max > 0 && output.wear == output.wear_max);
        assert_eq!(player.skills[0].exp, 2);
    }

    #[test]
    fn medicine_uses_cursor_then_reports_floor_output() {
        let (items, crafting) = catalogues();
        let recipe = crafting
            .recipe(7, "止血散")
            .expect("medicine recipe")
            .clone();
        let mut player = learned_player("制药", 0);
        put_material(
            &mut player,
            &items,
            0,
            &recipe.ingredients[0].item.item_name,
            recipe.ingredients[0].quantity * 2,
            0,
            0,
        );
        let mut rng = StdRng::seed_from_u64(7);
        let first = execute(
            7,
            "止血散",
            &mut player,
            &crafting,
            &items,
            20_000,
            &mut rng,
        );
        assert!(first.ok);
        assert_eq!(player.inventory.cursor.as_ref().unwrap().name, "止血散");
        let second = execute(
            7,
            "止血散",
            &mut player,
            &crafting,
            &items,
            20_000,
            &mut rng,
        );
        assert!(second.ok);
        assert_eq!(second.floor_output.as_ref().unwrap().name, "止血散");
        assert_eq!(player.skills[0].exp, 2);
        assert_eq!(
            player.inventory.source_item_receipts.len(),
            1,
            "floor output is not a client item receipt"
        );
        assert_eq!(player.inventory.source_item_receipts[0].name, "止血散");
        assert_eq!(player.inventory.source_item_receipts[0].quantity, 1);
    }

    #[test]
    fn epuration_preserves_source_quotient_remainder_and_binding() {
        let (items, crafting) = catalogues();
        let mut player = learned_player("", 0);
        put_material(&mut player, &items, 0, "孔雀石", 32, 2, 0);
        let item = player.inventory.craft[0].as_mut().unwrap();
        item.bound = true;
        item.expires_at_day = 22_222;
        let mut rng = StdRng::seed_from_u64(11);
        let outcome = execute(11, "", &mut player, &crafting, &items, 20_000, &mut rng);
        assert!(outcome.ok);
        let outputs: Vec<_> = player.inventory.craft.iter().flatten().collect();
        assert_eq!(outputs.len(), 2);
        assert_eq!((outputs[0].quantity, outputs[0].quality), (2, 2));
        assert_eq!(outcome.consumed, ["孔雀石×30"]);
        assert_eq!((outputs[1].quantity, outputs[1].quality), (2, 0));
        assert!(outputs
            .iter()
            .all(|item| item.bound && item.expires_at_day == 22_222));
    }

    #[test]
    fn material_epuration_preserves_step_costs_legacy_stacks_and_gem_rules() {
        let (items, crafting) = catalogues();
        let mut rng = StdRng::seed_from_u64(11);
        for (name, quality, required, target) in [
            ("孔雀石", 0, 15, 2),
            ("孔雀石", 1, 5, 2),
            ("孔雀石", 2, 72, 4),
            ("孔雀石", 3, 9, 4),
            ("生命宝石", 0, 2, 1),
        ] {
            let mut player = learned_player("", 0);
            put_material(&mut player, &items, 0, name, required - 1, 2, quality);
            let run = |p: &mut PlayerState, rng: &mut StdRng| {
                execute(11, "", p, &crafting, &items, 20_000, rng)
            };
            assert_eq!(run(&mut player, &mut rng).reason, "material-quantity-too-low");
            let slot = player.inventory.craft[0].as_mut().unwrap();
            assert_eq!((slot.quantity, slot.quality), (required - 1, quality));
            slot.quantity = required;
            assert!(run(&mut player, &mut rng).ok);
            let output = player.inventory.craft[0].as_ref().unwrap();
            assert_eq!((output.item_class, output.quality, output.quantity), (2, target, 1));
        }
    }

    #[test]
    fn full_craft_box_cannot_destroy_leftover_materials() {
        let (items, crafting) = catalogues();
        let mut player = learned_player("", 0);
        for index in 0..player.inventory.craft.len() {
            put_material(&mut player, &items, index, "孔雀石", 16, 2, 0);
        }
        let mut rng = StdRng::seed_from_u64(11);
        let result = execute(11, "", &mut player, &crafting, &items, 20_000, &mut rng);
        assert_eq!(result.reason, "craft-container-full");
        assert!(player.inventory.craft.iter().all(|slot| {
            slot.as_ref().is_some_and(|s| (s.quality, s.quantity) == (0, 16))
        }));
    }

    #[test]
    fn optional_material_refinement_quotes_and_charges_all_crossed_steps() {
        let (items, crafting) = catalogues();
        let mut rng = StdRng::seed_from_u64(11);
        let mut player = learned_player("", 0);
        put_material(&mut player, &items, 0, "孔雀石", 1, 0, 0);
        player.level = 2;
        let run = |p: &mut PlayerState, rng: &mut StdRng| {
            execute(14, "", p, &crafting, &items, 20_000, rng)
        };
        assert_eq!(run(&mut player, &mut rng).reason, "refine-player-level-too-low:3");
        player.level = 120;
        for (cost, class, grade) in [(30, 0, 2), (70, 0, 4), (300, 1, 0)] {
            let before = (player.gold, player.numen);
            assert_eq!(
                crafting.cost_prompt(14, &player, &items),
                Some(CostPrompt::Confirm(format!(
                    "炼化孔雀石需要金钱{cost}，元神{cost}。确定开始炼化吗？"
                )))
            );
            assert!(run(&mut player, &mut rng).ok);
            assert_eq!(before.0 - player.gold, cost as u64);
            assert_eq!(before.1 - player.numen, cost);
            let slot = player.inventory.craft[0].as_ref().unwrap();
            assert_eq!((slot.item_class, slot.quality), (class, grade));
        }
    }

    #[test]
    fn repair_identify_and_destroy_apply_ordered_source_guards() {
        let (items, crafting) = catalogues();
        let mut player = learned_player("", 0);
        let mut equipment = items.new_slot("金鳞刀", 1).unwrap();
        equipment.wear = 50;
        player.inventory.craft[0] = Some(equipment);
        let mut rng = StdRng::seed_from_u64(18);
        let identify = execute(19, "", &mut player, &crafting, &items, 20_000, &mut rng);
        assert_eq!(identify.reason, "item-already-identified");
        let repair = execute(18, "", &mut player, &crafting, &items, 20_000, &mut rng);
        assert!(repair.ok);
        assert_eq!(player.inventory.craft[0].as_ref().unwrap().wear, 100);
        player.item_lock = true;
        let locked = execute(20, "", &mut player, &crafting, &items, 20_000, &mut rng);
        assert!(!locked.ok);
        assert_eq!(locked.reason, "item-lock");
        assert!(player.inventory.craft[0].is_some());
    }

    #[test]
    fn a_locked_inventory_refuses_every_life_skill_without_mutation() {
        // Arrange (ITEM-05)
        let (items, crafting) = catalogues();
        let mut player = learned_player("", 0);
        let equipment = items.new_slot("金鳞刀", 1).unwrap();
        player.inventory.craft[0] = Some(equipment);
        player.item_lock = true;
        let before = player.inventory.clone();
        let mut rng = StdRng::seed_from_u64(3);

        // Act
        let outcomes: Vec<_> = [10_u8, 11, 13, 14, 15, 18, 19]
            .into_iter()
            .map(|action| execute(action, "", &mut player, &crafting, &items, 20_000, &mut rng))
            .collect();

        // Assert
        assert!(outcomes
            .iter()
            .all(|outcome| !outcome.ok && outcome.reason == "item-lock-life-skill"));
        assert_eq!(
            serde_json::to_value(&player.inventory).unwrap(),
            serde_json::to_value(&before).unwrap()
        );
    }

    #[test]
    fn refine_cost_prompt_names_the_cost_refine_item_charges() {
        // Arrange (ITEM-04): CheckRefine for a 金鳞刀.
        let (items, crafting) = catalogues();
        let mut player = learned_player("", 0);
        let blade = items.new_slot("金鳞刀", 1).unwrap();
        let definition = items.definition("金鳞刀").unwrap();
        let score = blade.item_class * 5 + blade.quality;
        let (gold, numen) = crafting
            .refinement_step_cost(definition, &blade, score + 1)
            .expect("equipment refines");
        player.inventory.craft[0] = Some(blade);

        // Act
        let prompt = crafting.cost_prompt(14, &player, &items);

        // Assert
        assert_eq!(
            prompt,
            Some(CostPrompt::Confirm(format!(
                "炼化金鳞刀需要金钱{gold}，元神{numen}。确定开始炼化吗？"
            )))
        );
    }

    #[test]
    fn cost_prompts_refuse_with_the_original_texts() {
        // Arrange
        let (items, crafting) = catalogues();
        let mut maxed = learned_player("", 0);
        let mut blade = items.new_slot("金鳞刀", 1).unwrap();
        blade.item_class = 4;
        maxed.inventory.craft[0] = Some(blade);
        let empty = learned_player("", 0);

        // Act
        let refine_maxed = crafting.cost_prompt(14, &maxed, &items);
        let nothing = crafting.cost_prompt(14, &empty, &items);

        // Assert (Combined.cpp:1203)
        assert_eq!(refine_maxed, Some(CostPrompt::Refuse("此物品已经无法炼化".into())));
        assert_eq!(nothing, None);
    }

    #[test]
    fn refine_cost_prompt_refuses_the_last_step_without_a_price_row() {
        // Arrange: 仙器极品 (score 19); the 炼化 table has no target-20 row.
        let (items, crafting) = catalogues();
        let mut player = learned_player("", 0);
        let mut blade = items.new_slot("金鳞刀", 1).unwrap();
        blade.item_class = 3;
        blade.quality = 4;
        player.inventory.craft[0] = Some(blade);

        // Act
        let prompt = crafting.cost_prompt(14, &player, &items);

        // Assert
        assert_eq!(
            prompt,
            Some(CostPrompt::Refuse(
                "此物品已炼化到仙器极品，不能再炼化".into()
            ))
        );
    }

    #[test]
    fn sublimation_is_refused_and_leaves_the_pet_and_the_money_alone() {
        // Arrange
        let (items, crafting) = catalogues();
        let mut player = learned_player("", 0);
        player.level = 90;
        player.gold = 10_000_000;
        player.numen = 10_000_000;
        let mut pet = items.new_slot("雪刃虎", 1).unwrap();
        pet.pet_level = 90;
        player.inventory.craft[0] = Some(pet);
        let before = serde_json::to_value(&player).unwrap();

        // Act
        let prompt = crafting.cost_prompt(15, &player, &items);
        let outcome = execute(
            CraftOperation::Sublime as u8,
            "",
            &mut player,
            &crafting,
            &items,
            20_000,
            &mut StdRng::seed_from_u64(0),
        );

        // Assert
        assert_eq!(prompt, Some(CostPrompt::Refuse(sublimation_removed().into())));
        assert_eq!((outcome.ok, outcome.reason.as_str()), (false, "sublimation-removed"));
        assert_eq!(serde_json::to_value(&player).unwrap(), before);
    }

    #[test]
    fn refine_level_gate_names_the_required_character_level() {
        // Arrange (ITEM-12, GameMain.cpp:15408): a 3品 blade needs 15 * 3.
        let (items, crafting) = catalogues();
        let mut player = learned_player("", 0);
        player.level = 1;
        let mut blade = items.new_slot("金鳞刀", 1).unwrap();
        blade.item_class = 3;
        blade.quality = 0;
        player.inventory.craft[0] = Some(blade);

        // Act
        let outcome = execute(
            CraftOperation::Refine as u8,
            "",
            &mut player,
            &crafting,
            &items,
            20_000,
            &mut StdRng::seed_from_u64(0),
        );

        // Assert
        assert!(!outcome.ok);
        assert_eq!(outcome.reason, "refine-player-level-too-low:45");
    }

    /// Two craft items appended in order, then the older one (slot 0) is
    /// consumed so slot 0 is free for the next product.
    fn craft_bar_with_freed_head_slot(items: &ItemCatalogue) -> PlayerState {
        let mut player = learned_player("", 0);
        assert!(insert_craft(
            &mut player,
            items.new_slot("青龙刀", 1).unwrap()
        ));
        assert!(insert_craft(
            &mut player,
            items.new_slot("金鳞刀", 1).unwrap()
        ));
        let consumed = player.inventory.craft[0].take().unwrap();
        player
            .inventory
            .note_source_item_removed(consumed.source_instance_id);
        player
    }

    #[test]
    fn new_product_in_a_freed_lower_slot_joins_the_craft_list_tail() {
        // Arrange: GameMain.cpp:14862 `m_CombItem.AddTail(GetItem)`.
        let (items, _) = catalogues();
        let mut player = craft_bar_with_freed_head_slot(&items);
        assert!(insert_craft(
            &mut player,
            items.new_slot("止血草", 1).unwrap()
        ));
        assert_eq!(player.inventory.craft[0].as_ref().unwrap().name, "止血草");

        // Act
        let head = first_craft_item(&player).map(|(index, item)| (index, item.name.clone()));

        // Assert: the older 金鳞刀 in slot 1 is still the list head.
        assert_eq!(head, Some((1, "金鳞刀".to_string())));
    }

    #[test]
    fn destroy_rechecks_the_only_stack_when_the_timer_finishes() {
        let (items, crafting) = catalogues();
        let mut player = learned_player("", 0);
        let mut item = items.new_slot("小还丹", 2).unwrap();
        item.bound = true;
        item.source_instance_id = 21;
        let guard = item.discard_guard();
        player.inventory.craft[3] = Some(item.clone());
        assert!(validate_destroy(&player, guard).is_ok());
        let run = |player: &mut PlayerState, stamp| {
            execute_guarded(
                20,
                "",
                player,
                &crafting,
                &items,
                20_000,
                &mut StdRng::seed_from_u64(7),
                stamp,
            )
        };
        assert!(!run(&mut player, 0).ok);
        player.inventory.craft[0] = Some(items.new_slot("止血草", 1).unwrap());
        assert_eq!(run(&mut player, guard).reason, "stale-discard");
        assert!(player.inventory.craft[0].is_some());
        player.inventory.craft[0] = None;
        player.inventory.craft[3].as_mut().unwrap().quantity = 1;
        assert_eq!(run(&mut player, guard).reason, "stale-discard");
        player.inventory.craft[3] = Some(item.clone());
        player.inventory.craft[3]
            .as_mut()
            .unwrap()
            .source_instance_id += 1;
        assert_eq!(run(&mut player, guard).reason, "stale-discard");
        player.inventory.craft[3] = Some(item);
        assert!(run(&mut player, guard).ok);
        assert!(player.inventory.craft[3].is_none());
    }

    #[test]
    fn item_moved_into_a_freed_lower_craft_slot_joins_the_list_tail() {
        // Arrange: GameMain.cpp:3028 `case emComb: m_CombItem.AddTail(Item)`.
        let (items, _) = catalogues();
        let mut player = craft_bar_with_freed_head_slot(&items);
        player.inventory.bag[0] = Some(items.new_slot("止血草", 1).unwrap());

        // Act
        crate::inventory::move_item(
            &mut player.inventory,
            &items,
            ItemContainer::Bag,
            0,
            ItemContainer::Craft,
            0,
        )
        .expect("move into craft");

        // Assert
        assert_eq!(player.inventory.craft[0].as_ref().unwrap().name, "止血草");
        assert_eq!(player.inventory.source_ordered_craft_indices(), [1, 0]);
    }
}
