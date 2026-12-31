//! Recipes and what crafting returned.

use super::*;

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct CraftRecipeDef {
    pub action: u8,
    pub operation: String,
    pub recipe: String,
    pub output_item_id: String,
    pub output_item_name: String,
    pub output_quantity: u16,
    pub required_skill: String,
    pub required_skill_level: u8,
    pub ingredients: Vec<CraftIngredientDef>,
    pub available: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct CraftResult {
    pub phase: CraftPhase,
    pub ok: bool,
    pub action: u8,
    pub operation: String,
    pub recipe: String,
    pub output_item: String,
    pub quantity: u16,
    pub consumed: Vec<String>,
    pub reason: String,
    pub delay_seconds: u8,
    pub gold: u64,
    pub numen: i32,
    pub skill_name: String,
    pub skill_level: u8,
    pub skill_exp: i32,
    pub remaining: u8,
}
