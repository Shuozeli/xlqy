//! Recipes and what crafting returned.

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct CraftIngredientDef {
    pub item_id: String,
    pub item_name: String,
    pub quantity: u16,
    pub available: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum CraftPhase {
    #[default]
    Unspecified,
    Pending,
    Completed,
    /// KmCombined::EnhanceItem's confirm (Combined.cpp:1299-1319). Never kept
    /// in `craft_result`: decoding moves it to `enhance_prompt`.
    Confirm,
}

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
