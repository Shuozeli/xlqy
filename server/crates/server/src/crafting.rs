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


mod catalogue;
mod enhancement;
mod operations;
mod validation;

#[cfg(test)]
use catalogue::{first_craft_item, insert_craft};
pub(crate) use catalogue::{
    add_live_exp, consume_bag_at, source_pet_life_max, sublimation_removed, CraftContract,
    CraftingSources, DecompositionOutput, DecompositionRule, EnchantmentRule, EpurationRule,
    EquipmentEnhancement, EquipmentEnhancementRule, ItemReference, LifeSkillDefinition,
    PairedSource, QuantityReference, RecipeSource, RefinementRule, SourceCounts,
    SourceCraftingFile, SourceRecord, SublimationRule,
};
pub use catalogue::{CostPrompt, CraftOutcome, CraftRecipe, CraftingCatalogue};
pub(crate) use enhancement::STAR_GUARD_ITEM;
#[cfg(test)]
pub use enhancement::SourceEnhancementPrompt;
#[cfg(test)]
use operations::decompose;
pub(crate) use operations::{execute_guarded, validate_destroy};
pub use operations::execute;

#[cfg(test)]
mod tests;
