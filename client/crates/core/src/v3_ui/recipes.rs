//! What the workshop can make, for every client: instant 「灵气滤鼎」
//! purification, the 6 tracks of player alchemy, talismans and repair kits, and
//! what a repair costs.
//!
//! Items, counts, fees and healing are the server's own (`tables`, made from
//! `data/` by `build_support/v3_tables.rs`). Only what a recipe is called and
//! what it does is written here.

use super::format_money_zh;
use super::tables::{ALCHEMY_RULES, FILTER_RULES, HEALING, REPAIR_COSTS};

#[derive(Clone, Copy)]
pub struct FilterRecipeUi {
    pub id: &'static str,
    pub family: u8, // 0=mining, 1=gathering, 2=peeling, 3=sand
    pub label: &'static str,
    pub input_item: &'static str,
    pub input_count: u64,
    pub catalyst_count: u64,
    pub money_fee: u64,
    pub extra_item: Option<(&'static str, u64)>,
    pub output_item: &'static str,
    pub output_count: u64,
    pub byproduct_sand: &'static str,
    pub byproduct_count: u64,
}

#[derive(Clone)]
pub struct AlchemyRecipeUi {
    pub id: &'static str,
    pub track: u8, // 0=recovery, 1=farming, 2=combat, 3=protection, 4=talisman_pet, 5=repair_kit
    pub tier: u8,
    pub output_item: &'static str,
    pub output_count: u64,
    pub effect: String,
    pub ingredients: &'static [(&'static str, u64)],
    pub money_fee: u64,
    pub npc_price: Option<u64>,
}

/// What a medicine gives back: a share of the most 气血 one can have (in ten
/// thousandths), but never less than `at_least`.
pub(super) struct Healing {
    pub item: &'static str,
    pub at_least: u64,
    pub permyriad: u64,
    pub seconds: u64,
}

#[derive(Clone, Copy)]
pub struct RepairTierUi {
    pub tier: u8,
    pub tier_label: &'static str,
    /// What it costs to repair a piece that is worn out.
    pub full_cost: u64,
}

pub fn filter_recipes() -> impl Iterator<Item = FilterRecipeUi> {
    FILTER_RULES
        .iter()
        .map(|rule| FilterRecipeUi { label: filter_label(rule.id), ..*rule })
}

pub fn alchemy_recipes() -> impl Iterator<Item = AlchemyRecipeUi> {
    ALCHEMY_RULES
        .iter()
        .map(|rule| AlchemyRecipeUi { effect: effect(rule), ..rule.clone() })
}

pub fn repair_tiers() -> [RepairTierUi; 5] {
    let labels = [
        crate::tr!("凡器 (T1)"),
        crate::tr!("法器 (T2)"),
        crate::tr!("宝器 (T3)"),
        crate::tr!("仙器 (T4)"),
        crate::tr!("神器 (T5)"),
    ];
    std::array::from_fn(|tier| RepairTierUi {
        tier: tier as u8,
        tier_label: labels[tier],
        full_cost: REPAIR_COSTS[tier],
    })
}

/// Empty for a recipe without a name here; the tests refuse one.
fn filter_label(id: &str) -> &'static str {
    match id {
        "ore_1_2" => crate::tr!("矿石提纯 T1→T2"),
        "ore_2_3" => crate::tr!("矿石提纯 T2→T3"),
        "ore_3_4" => crate::tr!("矿石提纯 T3→T4"),
        "ore_4_5" => crate::tr!("矿石提纯 T4→T5"),
        "herb_1_2" => crate::tr!("药草提纯 T1→T2"),
        "herb_2_3" => crate::tr!("药草提纯 T2→T3"),
        "herb_3_4" => crate::tr!("药草提纯 T3→T4"),
        "herb_4_5" => crate::tr!("药草提纯 T4→T5"),
        "peel_1_2" => crate::tr!("剥取提纯 T1→T2"),
        "peel_2_3" => crate::tr!("剥取提纯 T2→T3"),
        "peel_3_4" => crate::tr!("剥取提纯 T3→T4"),
        "peel_4_5" => crate::tr!("剥取提纯 T4→T5"),
        "sand_1_2" => crate::tr!("灵砂凝炼 凡→灵"),
        "sand_2_3" => crate::tr!("灵砂凝炼 灵→宝"),
        "sand_3_4" => crate::tr!("灵砂凝炼 宝→仙"),
        "sand_4_5" => crate::tr!("灵砂凝炼 仙→神"),
        "ore_t8_sand" => crate::tr!("八级矿精炼→神阶灵砂"),
        "herb_t8_sand" => crate::tr!("八级草精炼→神阶灵砂"),
        "peel_t8_sand" => crate::tr!("八级皮精炼→神阶灵砂"),
        _ => "",
    }
}

/// What the made item does on the server; empty for one without a text here,
/// which the tests refuse.
fn effect(recipe: &AlchemyRecipeUi) -> String {
    if let Some(healing) = HEALING.iter().find(|healing| healing.item == recipe.output_item) {
        return crate::tr!(
            "{}秒内回复最大气血的 {}%（至少 {} 点）",
            healing.seconds,
            healing.permyriad as f64 / 100.0,
            healing.at_least
        );
    }
    let text = match recipe.id {
        "heal_t4" => crate::tr!("立即回复 5000 点体力"),
        // The four pills are scripts of the item: `AddFlagTime(…, 3600)`.
        "combat_def" => crate::tr!("1小时内物理和法术防御翻倍"),
        "combat_hp" => crate::tr!("1小时内气血上限翻倍"),
        "combat_atk" => crate::tr!("1小时内物理和法术攻击翻倍"),
        "combat_leech" => crate::tr!("1小时内造成的伤害翻倍"),
        "protect_revive" => crate::tr!("战败后原地满血无损复活"),
        "protect_immortal" => crate::tr!("24小时内怪物打不死你（华中无效）"),
        "talisman_wx_gold" => crate::tr!("精准定为金系五行"),
        "talisman_wx_wood" => crate::tr!("精准定为木系五行"),
        "talisman_wx_water" => crate::tr!("精准定为水系五行"),
        "talisman_wx_fire" => crate::tr!("精准定为火系五行"),
        "talisman_wx_earth" => crate::tr!("精准定为土系五行"),
        "pet_spring_craft" => crate::tr!("为单宠注入 24h 绑定灵泉（随交易转移）"),
        "repair_kit_t1" => crate::tr!("免费修满凡器耐久"),
        "repair_kit_t2" => crate::tr!("免费修满法器耐久"),
        "repair_kit_t3" => crate::tr!("免费修满宝器耐久"),
        "repair_kit_t4" => crate::tr!("免费修满仙器耐久"),
        "repair_kit_t5" => crate::tr!("免费修满神器耐久"),
        "t8_combat_atk" => crate::tr!("1小时内物理和法术攻击翻倍"),
        "t8_combat_leech" => crate::tr!("1小时内造成的伤害翻倍"),
        "t8_protect_immortal" => crate::tr!("24小时内怪物打不死你（华中无效）"),
        "t8_enhance_gem" => crate::tr!("凝聚太古矿晶炼成强化宝石×2"),
        "t8_lucky_talisman" => crate::tr!("凝聚神木仙露炼成强化幸运符×2"),
        "t8_pet_spring" => crate::tr!("为单宠注入 24h 绑定灵泉（双倍产出）"),
        "t8_repair_kit" => crate::tr!("免灵砂直出补天修器包，免费修满神器耐久"),
        _ => "",
    };
    text.to_owned()
}

/// Whether 藏珍阁 sells the item too, and for how much.
pub fn shop_note(price: Option<u64>) -> String {
    match price {
        Some(price) => crate::tr!("藏珍阁也卖：{}钱", format_money_zh(price)),
        None => crate::tr!("藏珍阁不卖").to_owned(),
    }
}

#[cfg(test)]
#[path = "recipes_tests.rs"]
mod tests;
