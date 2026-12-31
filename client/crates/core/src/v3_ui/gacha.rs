//! The prizes of 万兽仙坛: the 16 slots of its ring, their tiers and what each
//! does.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum GachaTier {
    Growth = 0,
    Rare = 1,
    Mythic = 2,
}

impl GachaTier {
    pub const fn from_u8(v: u8) -> Self {
        match v {
            2 => Self::Mythic,
            1 => Self::Rare,
            _ => Self::Growth,
        }
    }

    pub fn short_badge(self) -> &'static str {
        match self {
            Self::Mythic => crate::tr!("神兽"),
            Self::Rare => crate::tr!("珍稀"),
            Self::Growth => crate::tr!("补给"),
        }
    }

    pub fn full_label(self) -> &'static str {
        match self {
            Self::Mythic => crate::tr!("传世神兽"),
            Self::Rare => crate::tr!("珍稀灵兽"),
            Self::Growth => crate::tr!("成长补给"),
        }
    }

    pub fn emblem_char(self) -> &'static str {
        match self {
            Self::Mythic => crate::tr!("神"),
            Self::Rare => crate::tr!("灵"),
            Self::Growth => crate::tr!("丹"),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PrizeSlot {
    pub index: usize,
    pub short_label: &'static str,
    pub canonical_item: &'static str,
    pub tier: GachaTier,
    pub count: u32,
    pub passive: &'static str,
}

/// Build the 16 localized clockwise prize slots matching `data/v3` pets & gacha rules.
pub fn wheel_slots() -> [PrizeSlot; 16] {
    [
        PrizeSlot {
            index: 0,
            short_label: crate::tr!("齐天大圣"),
            canonical_item: "齐天大圣",
            tier: GachaTier::Mythic,
            count: 1,
            passive: crate::tr!("对首领伤害 +15%，每 6 次攻击必触发暴击"),
        },
        PrizeSlot {
            index: 1,
            short_label: crate::tr!("灵泉露"),
            canonical_item: "单宠灵泉露",
            tier: GachaTier::Growth,
            count: 1,
            passive: crate::tr!("为单只宠物注入 24h 灵泉（随宠物交易转移）"),
        },
        PrizeSlot {
            index: 2,
            short_label: crate::tr!("冬之仙子"),
            canonical_item: "冬之仙子",
            tier: GachaTier::Mythic,
            count: 1,
            passive: crate::tr!("致命免死无敌 3 秒并回血 35%（冷却 180 秒），减伤 10%"),
        },
        PrizeSlot {
            index: 3,
            short_label: crate::tr!("仙灵兽"),
            canonical_item: "仙灵兽",
            tier: GachaTier::Rare,
            count: 1,
            passive: crate::tr!("珍稀灵兽 · 高攻速敏捷助战，单宠灵泉可继承"),
        },
        PrizeSlot {
            index: 4,
            short_label: crate::tr!("雪刃虎"),
            canonical_item: "雪刃虎",
            tier: GachaTier::Mythic,
            count: 1,
            passive: crate::tr!("攻击 22% 触发 60% 范围溅射，附带 5% 攻击吸血"),
        },
        PrizeSlot {
            index: 5,
            short_label: crate::tr!("兽魂石×2"),
            canonical_item: "兽魂石",
            tier: GachaTier::Growth,
            count: 2,
            passive: crate::tr!("宠物资质突破与觉醒核心消耗材料"),
        },
        PrizeSlot {
            index: 6,
            short_label: crate::tr!("哮天犬"),
            canonical_item: "哮天犬",
            tier: GachaTier::Rare,
            count: 1,
            passive: crate::tr!("珍稀灵兽 · 追猎破防，华中手打追击利器"),
        },
        PrizeSlot {
            index: 7,
            short_label: crate::tr!("经验丹×2"),
            canonical_item: "宠物经验丹",
            tier: GachaTier::Growth,
            count: 2,
            passive: crate::tr!("快速提升出战宠物等级与基础成长属性"),
        },
        PrizeSlot {
            index: 8,
            short_label: crate::tr!("金猪"),
            canonical_item: "金猪",
            tier: GachaTier::Mythic,
            count: 1,
            passive: crate::tr!("击杀金钱 +25%，装备回收金钱 +15%，装备掉率 +10%"),
        },
        PrizeSlot {
            index: 9,
            short_label: crate::tr!("红斗篷"),
            canonical_item: "红斗篷",
            tier: GachaTier::Mythic,
            count: 1,
            passive: crate::tr!("披风破空 · 全属性 +6%，移速 +12%，对首领伤害 +12%，每 8 击必暴击"),
        },
        PrizeSlot {
            index: 10,
            short_label: crate::tr!("启娴仙子"),
            canonical_item: "启娴仙子",
            tier: GachaTier::Mythic,
            count: 1,
            passive: crate::tr!("五行攻击 +12%，技能冷却 -10%，每秒回蓝 2%"),
        },
        PrizeSlot {
            index: 11,
            short_label: crate::tr!("自动复活"),
            canonical_item: "宠物自动复活卷轴",
            tier: GachaTier::Growth,
            count: 1,
            passive: crate::tr!("带在身上，出战宠物死亡时原地满血复活，不降低忠诚度"),
        },
        PrizeSlot {
            index: 12,
            short_label: crate::tr!("高乐"),
            canonical_item: "高乐",
            tier: GachaTier::Mythic,
            count: 1,
            passive: crate::tr!("全属性 +8%，移速 +12%，个人掉落保底推进 +30%"),
        },
        PrizeSlot {
            index: 13,
            short_label: crate::tr!("幻月兔"),
            canonical_item: "幻月兔精灵",
            tier: GachaTier::Rare,
            count: 1,
            passive: crate::tr!("珍稀灵兽 · 灵巧闪避与月华回灵"),
        },
        PrizeSlot {
            index: 14,
            short_label: crate::tr!("5万钱"),
            canonical_item: "钱袋(5万)",
            tier: GachaTier::Growth,
            count: 1,
            passive: crate::tr!("直接入账 5万 钱（0% 税全服自由流通）"),
        },
        PrizeSlot {
            index: 15,
            short_label: crate::tr!("熊猫"),
            canonical_item: "熊猫",
            tier: GachaTier::Rare,
            count: 1,
            passive: crate::tr!("珍稀灵兽 · 厚血稳防，单刷 Boss 护主好帮手"),
        },
    ]
}

/// Ten Mythic lineage passive rows shown in the 「奖池概率」 disclosure modal
/// covering all 14 传世神兽 from `data/v3` pets & gacha rules.
pub fn mythic_passive_rows() -> [(&'static str, &'static str); 10] {
    [
        (
            crate::tr!("红斗篷/极品"),
            crate::tr!("全属性+6~9% · 移速+12~15% · 首领+12~16% · 必暴"),
        ),
        (
            crate::tr!("齐天大圣"),
            crate::tr!("对首领伤害 +15% · 每 6 次攻击必暴击"),
        ),
        (
            crate::tr!("雪刃虎"),
            crate::tr!("22% 触发 60% 范围溅射 · 攻击吸血 +5%"),
        ),
        (
            crate::tr!("冬之仙子/幻灵"),
            crate::tr!("致命免死无敌 2~3 秒回血 30~35% · 减伤 9~10%"),
        ),
        (
            crate::tr!("启娴仙子/幻灵"),
            crate::tr!("五行攻击 +10~12% · 冷却 -9~10% · 回蓝 2%/s"),
        ),
        (
            crate::tr!("噬炎鸟"),
            crate::tr!("五行攻击 +14% · 20% 触发 55% 烈焰溅射"),
        ),
        (
            crate::tr!("冥光狼"),
            crate::tr!("攻击吸血 +6% · 对首领伤害 +12% · 移速 +10%"),
        ),
        (
            crate::tr!("从从"),
            crate::tr!("装备掉率 +12% · 保底推进 +25% · 移速 +10%"),
        ),
        (
            crate::tr!("金猪"),
            crate::tr!("击杀钱 +25% · 回收钱 +15% · 装备掉率 +10%"),
        ),
        (
            crate::tr!("高乐/极品"),
            crate::tr!("全属性 +8~11% · 移速 +12% · 保底推进 +30%"),
        ),
    ]
}

/// How often each tier comes: its share, and what is in it.
pub fn gacha_rates() -> [(GachaTier, &'static str, &'static str); 3] {
    [
        (GachaTier::Mythic, "0.6%", crate::tr!("14只传世神兽（120抽必出）")),
        (GachaTier::Rare, "6.4%", crate::tr!("30只珍稀灵兽（25抽必出）")),
        (GachaTier::Growth, "93.0%", crate::tr!("灵泉露 / 兽魂石 / 补给")),
    ]
}

/// The line above the ring.
pub fn gacha_hint() -> &'static str {
    crate::tr!("悬停任意宫格预览神兽被动 · 传世神兽 120 抽必出 · 珍稀灵兽 25 抽必出")
}

/// The ring has one slot for 幻月兔 and 幻月兔精灵.
fn ring_name(item_name: &str) -> &str {
    if item_name == "幻月兔" {
        "幻月兔精灵"
    } else {
        item_name
    }
}

/// Resolve any server-rolled reward item name to its 16-slot perimeter index.
pub fn resolve_slot_for_outcome(item_name: &str, tier: u8) -> usize {
    let slots = wheel_slots();
    if let Some(s) = slots
        .iter()
        .find(|s| s.canonical_item == ring_name(item_name))
    {
        return s.index;
    }
    if item_name == "极品红斗篷" {
        return 9;
    }
    if item_name == "极品高乐" {
        return 12;
    }
    if item_name == "冬之幻灵" {
        return 2;
    }
    if item_name == "启娴幻灵" {
        return 10;
    }
    let want = GachaTier::from_u8(tier);
    let mut hash: usize = 5381;
    for b in item_name.bytes() {
        hash = hash.wrapping_mul(33).wrapping_add(usize::from(b));
    }
    let matching: Vec<usize> = slots
        .iter()
        .filter(|s| s.tier == want)
        .map(|s| s.index)
        .collect();
    if matching.is_empty() {
        0
    } else {
        matching[hash % matching.len()]
    }
}

/// The passive or flavor subtitle of a rolled item.
pub fn passive_for_item(item_name: &str, tier: u8) -> &'static str {
    if item_name == "极品红斗篷" {
        return crate::tr!("超凡红披风 · 全属性 +9%，移速 +15%，对首领伤害 +16%，每 6 击必暴击");
    }
    if item_name == "极品高乐" {
        return crate::tr!("全属性 +11%，移速 +12%，个人掉落保底推进 +30%");
    }
    if item_name == "冬之幻灵" {
        return crate::tr!("幻蝶护体 · 致命免死无敌 2 秒并回血 30%（冷却 200 秒），减伤 9%");
    }
    if item_name == "启娴幻灵" {
        return crate::tr!("幽烟灵诀 · 五行攻击 +10%，技能冷却 -9%，每秒回蓝 2%");
    }
    if item_name == "噬炎鸟" {
        return crate::tr!("焚天烈焰 · 五行攻击 +14%，攻击 20% 触发 55% 烈焰范围溅射");
    }
    if item_name == "冥光狼" {
        return crate::tr!("幽冥噬魂 · 攻击吸血 +6%，对首领伤害 +12%，移速 +10%");
    }
    if item_name == "从从" {
        return crate::tr!("祥瑞神犬 · 装备掉率 +12%，个人保底推进 +25%，移速 +10%");
    }
    let slots = wheel_slots();
    if let Some(s) = slots
        .iter()
        .find(|s| s.canonical_item == ring_name(item_name))
    {
        return s.passive;
    }
    match GachaTier::from_u8(tier) {
        GachaTier::Mythic => crate::tr!("传世神兽 · 携带专属战斗与打宝被动，可绑定单宠灵泉"),
        GachaTier::Rare => crate::tr!("珍稀灵兽 · 原版经典仙侠战宠，支持单宠灵泉与自由交易"),
        GachaTier::Growth => crate::tr!("已存入背包"),
    }
}

#[cfg(test)]
#[path = "gacha_tests.rs"]
mod tests;
