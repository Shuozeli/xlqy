//! Client-side enhancement preview mirroring `data/items/enhancement_rules`
//! and `server/crates/server/src/crafting.rs`.
//!
//! Server remains 100% authoritative when `C2sCraft { action: ENHANCE_ACTION }`
//! executes; this module only surfaces accurate cost, success rate, risk, charm
//! availability, and pity progress before the player clicks.

use crate::auto_enhance::box_item;
use crate::world::{ItemInstance, WorldSnapshot};

/// `(gem_quantity, gold_factor, numen_factor, success_percent, failure_regress)`
/// for current star `0..=15` (a copy of `data/items/enhancement_rules`; a test compares them).
pub(super) const RULES_BY_STAR: [(u16, u64, i32, u8, u8); 16] = [
    (1, 30, 1, 90, 0),
    (1, 60, 2, 80, 1),
    (1, 90, 3, 80, 2),
    (1, 120, 4, 70, 3),
    (1, 150, 5, 70, 1),
    (1, 180, 6, 60, 2),
    (2, 210, 7, 60, 1),
    (2, 240, 8, 50, 2),
    (2, 240, 8, 50, 1),
    (2, 240, 8, 40, 1),
    (2, 240, 8, 40, 1),
    (3, 240, 8, 40, 1),
    (4, 300, 10, 40, 1),
    (5, 330, 11, 40, 1),
    (6, 360, 12, 40, 1),
    (7, 390, 13, 40, 1),
];

/// Where pets stop on a server that does not say (before 2026-12-29).
const PET_STAR_CAP_UNSAID: u8 = 11;

/// `equip_slot` carries the source item kind (8 for a pet), not the index of
/// the paper-doll slot (9).
pub fn is_pet(item: &ItemInstance) -> bool {
    u8::try_from(item.equip_slot)
        .is_ok_and(|kind| crate::model::EquipSlot::Pet.accepts_kind(kind))
}

/// Max enhancement star of one item. A pet has the limit of its class and
/// the one the server named at login.
pub fn star_cap(world: &WorldSnapshot, item: &ItemInstance) -> u8 {
    let class_cap = star_cap_for_class(item.item_class);
    match (is_pet(item), world.pet_star_cap) {
        (false, _) => class_cap,
        (true, 0) => class_cap.min(PET_STAR_CAP_UNSAID),
        (true, most) => class_cap.min(most),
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

/// The piece in 欧冶子's box.
pub fn enhance_preview(world: &WorldSnapshot) -> EnhancePreviewView {
    enhance_preview_of(world, box_item(&world.craft))
}

/// The next step of any piece, wherever it is.
pub fn enhance_preview_of(world: &WorldSnapshot, item: Option<&ItemInstance>) -> EnhancePreviewView {
    let gems_available = count_bag_item(&world.bag, "强化宝石");
    let luck_charms = count_bag_item(&world.bag, "强化幸运符");
    let protect_charms = count_bag_item(&world.bag, "强化保护");
    let spirit_charms = count_bag_item(&world.bag, "强化灵符");
    let gold_available = world.char.gold.max(0) as u64;
    let numen_available = world.char.numen.max(0) as i32;
    let pity_points = world.equipment_workshop.enhance_pity;
    let notice = world.equipment_workshop.last_enhance_notice.clone();

    let Some(item) = item else {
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
    let star_cap = star_cap(world, item);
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

    if item.item_class <= 0 || req_level <= 0 {
        base.refusal_reason = crate::tr!("凡器和0级装备不可强化").to_string();
        return base;
    }
    if current_star >= star_cap {
        base.refusal_reason = if item.item_class == 3 {
            crate::tr!("仙器已达最高 7★，神器仅通过打怪与首领掉落获得（最高 16★）").to_string()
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
        base.refusal_reason = crate::tr!("钱不足（需要 {}）", gold_required);
    } else if numen_available < numen_required {
        base.refusal_reason = crate::tr!("元神不足（需要 {}）", numen_required);
    } else {
        base.can_enhance = true;
    }
    base
}
