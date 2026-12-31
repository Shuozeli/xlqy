//! Which items have a light, and how bright. The phone reads this file too.

use xlqy_core::v3_ui::{UiEquipEntry, UiStackEntry};
use xlqy_core::ItemView;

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
}

/// Canonical 14 传世神兽 (incl. 红斗篷/极品红斗篷) and mythic-grade items worthy of prismatic chasing glow.
fn is_mythic_pet_or_relic_name(name: &str) -> bool {
    let n = name.trim();
    n.contains("红斗篷")
        || n.contains("冬之仙子")
        || n.contains("启娴仙子")
        || n.contains("冬之幻灵")
        || n.contains("启娴幻灵")
        || n.contains("雪刃虎")
        || n.contains("齐天大圣")
        || n.contains("噬炎鸟")
        || n.contains("冥光狼")
        || n.contains("从从")
        || n.contains("金猪")
        || n.contains("高乐")
        || n.contains("九天玄凰")
        || n.contains("七彩玉莲")
        || n.contains("神兽")
}

/// Rare gacha spirit pets (30 total), rare Boss special-affix mounts, and key top-tier relics.
fn is_immortal_rare_name(name: &str) -> bool {
    let n = name.trim();
    n == "天兽令"
        || n == "免死丹"
        || n == "单宠灵泉露"
        || n == "扣扣"
        || n == "人参果"
        || n == "小飞鱼"
        || n == "盘丝仙子"
        || n == "万毒蝎王"
        || n == "仙灵兽"
        || n == "稚火龙"
        || n == "西施犬"
        || n == "熊猫"
        || n == "团团"
        || n == "圆圆"
        || n == "玄武地精"
        || n == "冥海龙女"
        || n == "腐骨恶灵"
        || n == "骷髅战魂"
        || n == "炙岩魔"
        || n == "巨象"
        || n == "企鹅"
        || n == "犀牛"
        || n == "幻月兔精灵"
        || n == "幻月兔"
        || n == "嘉年华宠物"
        || n == "五彩花翎"
        || n == "哮天犬"
        || n == "疾步龙"
        || n == "梅花鹿"
        || n == "吉祥猪"
        || n == "金毛鸭"
        || n == "双尾浣熊"
        || n == "蓝灵兽"
        || n == "天灵焰"
        || n == "云晶雀"
        || n == "化神剑"
        || n == "烟波浩淼"
}

fn is_divine_relic_name(name: &str) -> bool {
    let n = name.trim();
    n == "神兵灵匣" || n.contains("神器")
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
    };
    (tier, flags)
}

/// Classify a V3 Infinite Vault stack / pet / mount tile (`∞ 无限仓库`).
pub fn classify_v3_stack(it: &UiStackEntry) -> (SlotAuraTier, SlotAuraFlags) {
    let flags = SlotAuraFlags {
        enchanted: false,
        god_roll: it.mount_affixes.len() >= 2,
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
