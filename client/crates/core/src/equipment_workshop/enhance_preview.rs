//! Client-side enhancement preview mirroring the crafting declaration
//! (`equipment_enhancement`) and `server/crates/server/src/crafting.rs`.
//!
//! Server remains 100% authoritative when `C2sCraft { action: ENHANCE_ACTION }`
//! executes; this module only surfaces accurate cost, success rate, risk, charm
//! availability, and pity progress before the player clicks.

use crate::auto_enhance::box_item;
use crate::world::{ItemInstance, WorldSnapshot};

/// `(gem_quantity, gold_factor, numen_factor, success_percent, failure_regress)`
/// for current star `0..=15` (exact copy of the crafting declaration table).
const RULES_BY_STAR: [(u16, u64, i32, u8, u8); 16] = [
    (1, 100, 10, 90, 0),
    (2, 200, 20, 80, 1),
    (3, 300, 30, 80, 2),
    (4, 400, 40, 70, 3),
    (5, 500, 50, 70, 1),
    (6, 600, 60, 60, 2),
    (7, 700, 70, 60, 1),
    (8, 800, 80, 50, 2),
    (9, 900, 90, 50, 1),
    (10, 1000, 100, 40, 1),
    (15, 2000, 200, 30, 2),
    (20, 3000, 300, 20, 3),
    (25, 4000, 400, 10, 1),
    (30, 5000, 500, 10, 2),
    (35, 6000, 600, 10, 3),
    (40, 7000, 700, 5, 4),
];

/// A pet stops here whatever its class (owner 2026-12-16;
/// `crafting::PET_ENHANCEMENT_STAR_CAP` on the server).
pub const PET_STAR_CAP: u8 = 11;

/// `equip_slot` carries the source item kind (8 for a pet), not the index of
/// the paper-doll slot (9).
pub fn is_pet(item: &ItemInstance) -> bool {
    u8::try_from(item.equip_slot)
        .is_ok_and(|kind| crate::model::EquipSlot::Pet.accepts_kind(kind))
}

/// Max enhancement star of one item.
pub fn star_cap(item: &ItemInstance) -> u8 {
    let class_cap = star_cap_for_class(item.item_class);
    if is_pet(item) {
        class_cap.min(PET_STAR_CAP)
    } else {
        class_cap
    }
}

/// Max enhancement star per source item class (`m_Class`).
pub fn star_cap_for_class(item_class: i64) -> u8 {
    match item_class {
        1 => 3,
        2 => 5,
        3 => 7,
        4 => 16,
        _ => 0,
    }
}

/// Enhancement stat multiplier in whole percent (`1.15^star * 100`).
pub fn star_bonus_percent(star: u8) -> u32 {
    let mut mult = 1.0_f64;
    for _ in 0..star {
        mult *= 1.15;
    }
    (mult * 100.0).round() as u32
}

pub fn count_bag_item(bag: &[ItemInstance], name: &str) -> u32 {
    bag.iter()
        .filter(|item| item.name == name)
        .map(|item| item.qty.max(0) as u32)
        .sum()
}

pub fn item_required_level(world: &WorldSnapshot, item: &ItemInstance) -> i32 {
    // A pet's level is its own, lowered by faith above 150 (never below 1);
    // the catalogue says 0 (`pets::source_item_level` on the server).
    if is_pet(item) {
        let discount = item.pet_faith.saturating_sub(150).max(0);
        return item.pet_level.saturating_sub(discount).max(1) as i32;
    }
    world
        .item_defs
        .iter()
        .find(|def| def.definition_id == item.definition_id || def.name == item.name)
        .map_or(0, |def| def.req.level as i32)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EnhancePreviewView {
    pub has_item: bool,
    pub item_name: String,
    pub current_star: u8,
    pub next_star: u8,
    pub star_cap: u8,
    pub current_mult_pct: u32,
    pub next_mult_pct: u32,
    pub base_success_pct: u8,
    pub effective_success_pct: u8,
    pub base_fail_drop: u8,
    pub effective_fail_drop: u8,
    pub gems_required: u16,
    pub gems_available: u32,
    pub gold_required: u64,
    pub gold_available: u64,
    pub numen_required: i32,
    pub numen_available: i32,
    pub luck_charms: u32,
    pub protect_charms: u32,
    pub spirit_charms: u32,
    pub pity_points: Option<u16>,
    pub can_enhance: bool,
    pub refusal_reason: String,
    pub notice: Option<(bool, String)>,
}

pub fn enhance_preview(world: &WorldSnapshot) -> EnhancePreviewView {
    let gems_available = count_bag_item(&world.bag, "强化宝石");
    let luck_charms = count_bag_item(&world.bag, "强化幸运符");
    let protect_charms = count_bag_item(&world.bag, "强化保护");
    let spirit_charms = count_bag_item(&world.bag, "强化灵符");
    let gold_available = world.char.gold.max(0) as u64;
    let numen_available = world.char.numen.max(0) as i32;
    let pity_points = world.equipment_workshop.enhance_pity;
    let notice = world.equipment_workshop.last_enhance_notice.clone();

    let Some(item) = box_item(&world.craft) else {
        return EnhancePreviewView {
            gems_available,
            gold_available,
            numen_available,
            luck_charms,
            protect_charms,
            spirit_charms,
            pity_points,
            refusal_reason: crate::tr!("请在左侧选择一件装备、坐骑或宠物").to_string(),
            notice,
            ..EnhancePreviewView::default()
        };
    };

    let current_star = item.enchant.clamp(0, 16) as u8;
    let star_cap = star_cap(item);
    let req_level = item_required_level(world, item);
    let current_mult_pct = star_bonus_percent(current_star);

    let mut base = EnhancePreviewView {
        has_item: true,
        item_name: crate::i18n::display_name(&item.name),
        current_star,
        next_star: current_star.saturating_add(1).min(star_cap),
        star_cap,
        current_mult_pct,
        next_mult_pct: star_bonus_percent(current_star.saturating_add(1).min(star_cap)),
        gems_available,
        gold_available,
        numen_available,
        luck_charms,
        protect_charms,
        spirit_charms,
        pity_points,
        notice,
        ..EnhancePreviewView::default()
    };

    if item.unidentified {
        base.refusal_reason = crate::tr!("未鉴定的装备不可强化").to_string();
        return base;
    }
    if item.item_class <= 0 || req_level <= 0 {
        base.refusal_reason = crate::tr!("凡器和0级装备不可强化").to_string();
        return base;
    }
    if current_star >= star_cap {
        base.refusal_reason = if item.item_class == 3 {
            crate::tr!("仙器已达最高 7★，前往「锻造神器」可突破至 16★").to_string()
        } else {
            crate::tr!("已达到当前品类最高强化星级（{}★）", star_cap)
        };
        return base;
    }

    let (gem_qty, gold_factor, numen_factor, success_pct, fail_drop) =
        RULES_BY_STAR[usize::from(current_star)];
    let level_u64 = req_level.max(1) as u64;
    let class_u64 = item.item_class.max(1) as u64;
    let gold_required = gold_factor.saturating_mul(level_u64).saturating_mul(class_u64);
    let numen_required = numen_factor
        .saturating_mul(req_level.max(1))
        .saturating_mul(item.item_class.max(1) as i32);

    let pity_guaranteed = pity_points.is_some_and(|p| p >= 200);
    let effective_success_pct = if pity_guaranteed {
        100
    } else if luck_charms > 0 {
        success_pct.saturating_add(10).min(100)
    } else {
        success_pct
    };
    let effective_fail_drop = if protect_charms > 0 || pity_guaranteed {
        0
    } else if spirit_charms > 0 {
        fail_drop.saturating_sub(1)
    } else {
        fail_drop
    };

    base.base_success_pct = success_pct;
    base.effective_success_pct = effective_success_pct;
    base.base_fail_drop = fail_drop;
    base.effective_fail_drop = effective_fail_drop;
    base.gems_required = gem_qty;
    base.gold_required = gold_required;
    base.numen_required = numen_required;

    if gems_available < u32::from(gem_qty) {
        base.refusal_reason = crate::tr!("强化宝石不足（需要 {} 颗）", gem_qty);
    } else if gold_available < gold_required {
        base.refusal_reason = crate::tr!("仙币不足（需要 {}）", gold_required);
    } else if numen_available < numen_required {
        base.refusal_reason = crate::tr!("元神不足（需要 {}）", numen_required);
    } else {
        base.can_enhance = true;
    }
    base
}
