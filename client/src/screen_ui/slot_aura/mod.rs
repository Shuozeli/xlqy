//! XLQY 3.0 60fps Animated Chasing-Border Slot Glow (`绕框炫光 / 跑马流光边`).
//!
//! Brings classic MMO mythic/epic visual prestige (DNF 史诗/神话流光边, 传奇/仙侠
//! 极品装备旋光) to every equipment, pet, mount, bag, stall, trade, and storage
//! slot while keeping icons 100% legible and common items visually calm:
//! - `MythicPet`: twin prismatic rainbow-gold-magenta-cyan chasing comets + star glints
//! - `Divine`: twin molten imperial-gold chasing comets + 45° foil sheen sweep + gold embers
//! - `Immortal`: single sleek royal-violet chasing comet + soft amethyst rim glow
//! - `Treasure`: subtle calm sapphire breathing rim (no chasing clutter)

mod geometry;
mod render;
#[cfg(test)]
mod tests;

use xlqy_core::v3_ui::{UiEquipEntry, UiStackEntry};
use xlqy_core::ItemView;

pub use render::{paint_slot_aura_back, paint_slot_aura_front};

/// Visual aura rarity grade for an inventory / paper-doll / stall / trade slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SlotAuraTier {
    /// 凡 / 法 — calm static slot border (zero visual noise).
    None,
    /// 宝器 — restrained sapphire breathing rim.
    Treasure,
    /// 仙器 / 珍稀灵兽 / Boss 词条坐骑 / 神器碎片 / 免死丹 — violet single-track chasing light.
    Immortal,
    /// 神器 / 神兵灵匣 — molten imperial gold twin chasing comets + diagonal sheen sweep.
    Divine,
    /// 6 大传世神兽 / 顶级神骑 / 天兽令 — prismatic gold-magenta-cyan twin chasing comets + star glints.
    MythicPet,
}

impl SlotAuraTier {
    /// Whether this aura animates continuously at 60fps (requests egui repaint).
    pub fn is_animated(self) -> bool {
        matches!(self, Self::Immortal | Self::Divine | Self::MythicPet)
    }
}

/// Optional bonus visual accent for god-roll gear (3+ gold affixes or active 24h enchant).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SlotAuraFlags {
    /// Active 24h enchantment (`附`) — adds cyan-gold secondary glint on comet heads.
    pub enchanted: bool,
    /// 3+ innate gold affixes (`极品三金`) — amplifies sparkle brightness.
    pub god_roll: bool,
    /// Pet-bound 灵泉 active — adds subtle emerald vitality shimmer.
    pub pet_spring: bool,
}

/// Canonical 14 传世神兽 (incl. 红斗篷/极品红斗篷) and mythic-grade items worthy of prismatic chasing glow.
fn is_mythic_pet_or_relic_name(name: &str) -> bool {
    let n = name.trim();
    n.contains(xlqy_core::tr!("红斗篷"))
        || n.contains(xlqy_core::tr!("冬之仙子"))
        || n.contains(xlqy_core::tr!("启娴仙子"))
        || n.contains(xlqy_core::tr!("冬之幻灵"))
        || n.contains(xlqy_core::tr!("启娴幻灵"))
        || n.contains(xlqy_core::tr!("雪刃虎"))
        || n.contains(xlqy_core::tr!("齐天大圣"))
        || n.contains(xlqy_core::tr!("噬炎鸟"))
        || n.contains(xlqy_core::tr!("冥光狼"))
        || n.contains(xlqy_core::tr!("从从"))
        || n.contains(xlqy_core::tr!("金猪"))
        || n.contains(xlqy_core::tr!("高乐"))
        || n.contains(xlqy_core::tr!("九天玄凰"))
        || n.contains(xlqy_core::tr!("七彩玉莲"))
        || n.contains(xlqy_core::tr!("神兽"))
}

/// Rare gacha spirit pets (30 total), rare Boss special-affix mounts, and key top-tier relics.
fn is_immortal_rare_name(name: &str) -> bool {
    let n = name.trim();
    n == xlqy_core::tr!("天兽令")
        || n == xlqy_core::tr!("神器碎片")
        || n == xlqy_core::tr!("免死丹")
        || n == xlqy_core::tr!("单宠灵泉露")
        || n == xlqy_core::tr!("扣扣")
        || n == xlqy_core::tr!("人参果")
        || n == xlqy_core::tr!("小飞鱼")
        || n == xlqy_core::tr!("盘丝仙子")
        || n == xlqy_core::tr!("万毒蝎王")
        || n == xlqy_core::tr!("仙灵兽")
        || n == xlqy_core::tr!("稚火龙")
        || n == xlqy_core::tr!("西施犬")
        || n == xlqy_core::tr!("熊猫")
        || n == xlqy_core::tr!("团团")
        || n == xlqy_core::tr!("圆圆")
        || n == xlqy_core::tr!("玄武地精")
        || n == xlqy_core::tr!("冥海龙女")
        || n == xlqy_core::tr!("腐骨恶灵")
        || n == xlqy_core::tr!("骷髅战魂")
        || n == xlqy_core::tr!("炙岩魔")
        || n == xlqy_core::tr!("巨象")
        || n == xlqy_core::tr!("企鹅")
        || n == xlqy_core::tr!("犀牛")
        || n == xlqy_core::tr!("幻月兔精灵")
        || n == xlqy_core::tr!("幻月兔")
        || n == xlqy_core::tr!("嘉年华宠物")
        || n == xlqy_core::tr!("五彩花翎")
        || n == xlqy_core::tr!("哮天犬")
        || n == xlqy_core::tr!("疾步龙")
        || n == xlqy_core::tr!("梅花鹿")
        || n == xlqy_core::tr!("吉祥猪")
        || n == xlqy_core::tr!("金毛鸭")
        || n == xlqy_core::tr!("双尾浣熊")
        || n == xlqy_core::tr!("蓝灵兽")
        || n == xlqy_core::tr!("天灵焰")
        || n == xlqy_core::tr!("云晶雀")
        || n == xlqy_core::tr!("化神剑")
        || n == xlqy_core::tr!("烟波浩淼")
}

fn is_divine_relic_name(name: &str) -> bool {
    let n = name.trim();
    n == xlqy_core::tr!("神兵灵匣") || n.contains(xlqy_core::tr!("神器"))
}

/// Classify a V3 Infinite Equipment Bag item (`装备背包`).
pub fn classify_v3_equip(eq: &UiEquipEntry) -> (SlotAuraTier, SlotAuraFlags) {
    let tier = match eq.tier {
        4.. => SlotAuraTier::Divine,
        3 => SlotAuraTier::Immortal,
        2 => SlotAuraTier::Treasure,
        _ => SlotAuraTier::None,
    };
    let flags = SlotAuraFlags {
        enchanted: eq.enchant_label.is_some(),
        god_roll: eq.gold_count() >= 3,
        pet_spring: false,
    };
    (tier, flags)
}

/// Classify a V3 Infinite Vault stack / pet / mount tile (`∞ 无限仓库`).
pub fn classify_v3_stack(it: &UiStackEntry) -> (SlotAuraTier, SlotAuraFlags) {
    let flags = SlotAuraFlags {
        enchanted: false,
        god_roll: it.mount_affixes.len() >= 2,
        pet_spring: it.pet_spring_remaining_secs > 0,
    };
    if is_mythic_pet_or_relic_name(&it.name) {
        return (SlotAuraTier::MythicPet, flags);
    }
    if is_divine_relic_name(&it.name) || it.mount_affixes.len() >= 2 {
        return (SlotAuraTier::Divine, flags);
    }
    if is_immortal_rare_name(&it.name) || !it.mount_affixes.is_empty() {
        return (SlotAuraTier::Immortal, flags);
    }
    (SlotAuraTier::None, flags)
}

/// Classify any native `ItemView` (Paper-Doll equipped gear/pet/mount, native
/// bag, Seller/Buyer stall slots, Direct Trade, and Storage).
pub fn classify_item_view(item: &ItemView) -> (SlotAuraTier, SlotAuraFlags) {
    let flags = SlotAuraFlags {
        enchanted: item.has_v3_enchant,
        god_roll: item.item_class >= 4 && item.enchant >= 9,
        pet_spring: false,
    };
    if is_mythic_pet_or_relic_name(&item.name) {
        return (SlotAuraTier::MythicPet, flags);
    }
    if item.item_class >= 4 || is_divine_relic_name(&item.name) {
        return (SlotAuraTier::Divine, flags);
    }
    if item.item_class == 3 || is_immortal_rare_name(&item.name) {
        return (SlotAuraTier::Immortal, flags);
    }
    if item.item_class == 2 {
        return (SlotAuraTier::Treasure, flags);
    }
    (SlotAuraTier::None, flags)
}

/// Deterministic stagger phase (`0.0..1.0`) from any slot/item seed so neighboring
/// slots flow organically instead of flashing in rigid lockstep.
pub fn phase_from_seed(seed: u64) -> f32 {
    let mut x = (seed as u32).wrapping_mul(0x9E37_79B9);
    x ^= x >> 16;
    x = x.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 13;
    (x & 0x00FF_FFFF) as f32 / 16_777_216.0
}
