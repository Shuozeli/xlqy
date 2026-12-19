//! The hover tooltip view model consumed by every item-slot window.
use super::{EquipSlot, ItemKind};

/// The full hover tooltip = static `ItemDef` (catalogue) ⋈ the concrete
/// `ItemSlot` instance at a slot. All derived (base stats from the def; enchant/
/// durability/bound from the instance; requirement-met vs the player). Pure.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct ItemTooltip {
    pub name: String,
    pub kind: ItemKind,                // 物品大类 (typed)
    pub equip_slot: Option<EquipSlot>, // None = 不可装备
    pub qty: i64,
    // per-instance modifiers
    pub enchant: i64,
    pub wear: i64,
    pub wear_max: i64,
    pub bound: bool,
    pub quality: i64,
    pub item_class: i64,
    pub unidentified: bool,
    pub wu_xing: u8,
    pub appearance_flags: u32,
    pub gem_count: i64,
    pub pet_name: String,
    pub pet_level: i64,
    pub pet_exp: i64,
    pub pet_life: i64,
    pub pet_faith: i64,
    pub sale_price: i64,
    /// Source `m_Cost` of an owned item (`m_SellCost = TRUE`), drawn as
    /// 卖出价格; 0 on shop shelves, which draw [`shop_price`] instead.
    pub sell_cost: i64,
    /// Authoritative shop shelf unit price (`S2cShopOpen` `ShopItemView.unit_price`), 0 outside shops.
    pub shop_price: u64,
    /// Currency used by [`shop_price`] (`Gold` for NPC shops, `ItemGold` for 藏珍阁).
    pub shop_currency: super::ShopCurrency,
    // base combat stats (from def)
    pub attack: [i64; 6],
    pub defend: [i64; 6],
    pub accuracy: i64,
    pub dodge: i64,
    pub life: i64,
    pub thew: i64,
    pub mana: i64,
    pub enhance: [i64; 4],
    pub restore: [i64; 4],
    pub fetch: [i64; 4],
    pub luck: i64,
    pub speed: i64,
    pub gem_max: i64,
    // requirements + whether the viewing player meets them
    pub req_level: i64,
    /// `KmItem::m_Level` before stars; `if (m_Level)` gates the 需要等级 line.
    pub req_base_level: i64,
    pub req_gender: i64,
    pub req_profession: i64,
    pub req_numen: i64,
    pub req_strength: i64,
    pub req_celerity: i64,
    pub req_body: i64,
    pub req_soul: i64,
    pub req_met: bool,
    pub req_gender_met: bool,
    pub req_profession_met: bool,
    pub req_level_met: bool,
    pub req_numen_met: bool,
    pub req_strength_met: bool,
    pub req_celerity_met: bool,
    pub req_body_met: bool,
    pub req_soul_met: bool,
    // consumable use (non-equipment)
    pub use_life: i64,
    pub use_thew: i64,
    pub use_mana: i64,
    pub duration_seconds: i64,
    /// Kind-11 restore floor for the viewing character, `[life, thew, mana]`
    /// (docs/potion-scaling-design.md).
    pub food_restore: [crate::item_catalogue::ScaledRestore; 3],
    pub cannot_drop: bool,
    pub cannot_trade: bool,
    pub cannot_player_sell: bool,
    pub description: String,
    /// Permanent uncapped stackable gem inlays.
    pub inlay_stacks: Vec<crate::equipment_progression::InlayStack>,
    /// 洗练 lines.
    pub refine_lines: Vec<crate::equipment_progression::RefineLine>,
    /// Source `m_Date` (有效期至 line), 0 = no expiry.
    pub expires_at_day: i32,
    /// Timed 灵泉 buff (pets): day it lasts through, heal and interval.
    pub pet_spring_expires_day: i32,
    pub pet_spring_heal: i64,
    pub pet_spring_interval_secs: i64,
    /// 宠物资质 (pets) and 坐骑升阶 (mounts).
    pub pet_aptitude: i64,
    pub mount_tier: i64,
    /// XLQY 3.0 innate affix display lines carried on stalls & trade tooltips.
    pub v3_innate_affixes: Vec<String>,
    /// XLQY 3.0 active 24h enchant display label.
    pub v3_enchant_label: String,
    /// XLQY 3.0 live remaining 24h enchant seconds.
    pub v3_enchant_remaining_secs: u64,
    /// XLQY 3.0 live remaining pet-bound 灵泉 seconds.
    pub v3_pet_spring_remaining_secs: u64,
}
