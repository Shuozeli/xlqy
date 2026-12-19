//! 16-slot Scheme A gacha ring catalog, mythic passive text, and dynamic
//! runtime sprite URL resolution (`world.item_defs` -> `asset_url`).
//!
//! Zero original game assets are embedded or committed here; every sprite is
//! loaded dynamically at runtime via the standard `world.item_defs` catalogue
//! with a crisp calligraphic tier emblem fallback while loading or offline.

use xlqy_core::world::WorldSnapshot;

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
            Self::Mythic => xlqy_core::tr!("神兽"),
            Self::Rare => xlqy_core::tr!("珍稀"),
            Self::Growth => xlqy_core::tr!("补给"),
        }
    }

    pub fn full_label(self) -> &'static str {
        match self {
            Self::Mythic => xlqy_core::tr!("传世神兽"),
            Self::Rare => xlqy_core::tr!("珍稀灵兽"),
            Self::Growth => xlqy_core::tr!("成长补给"),
        }
    }

    pub fn emblem_char(self) -> &'static str {
        match self {
            Self::Mythic => xlqy_core::tr!("神"),
            Self::Rare => xlqy_core::tr!("灵"),
            Self::Growth => xlqy_core::tr!("丹"),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PrizeSlot {
    pub index: usize,
    pub short_label: &'static str,
    pub canonical_item: &'static str,
    pub tier: GachaTier,
    pub _count: u32,
    pub passive: &'static str,
}

/// Clockwise 16 perimeter `(row, col)` coordinates on the 5×5 stage grid.
pub const GRID_POS: [(usize, usize); 16] = [
    (0, 0),
    (0, 1),
    (0, 2),
    (0, 3),
    (0, 4),
    (1, 4),
    (2, 4),
    (3, 4),
    (4, 4),
    (4, 3),
    (4, 2),
    (4, 1),
    (4, 0),
    (3, 0),
    (2, 0),
    (1, 0),
];

/// Rare (purple) ring slot indices used for dramatic Mythic purple→gold fake-stops.
pub const RARE_SLOT_INDICES: [usize; 5] = [3, 6, 9, 13, 15];

/// Build the 16 localized clockwise prize slots matching `data/v3/pets_gacha.json`.
pub fn wheel_slots() -> [PrizeSlot; 16] {
    [
        PrizeSlot {
            index: 0,
            short_label: xlqy_core::tr!("齐天大圣"),
            canonical_item: xlqy_core::tr!("齐天大圣"),
            tier: GachaTier::Mythic,
            _count: 1,
            passive: xlqy_core::tr!("对首领伤害 +15%，每 6 次攻击必触发暴击"),
        },
        PrizeSlot {
            index: 1,
            short_label: xlqy_core::tr!("灵泉露"),
            canonical_item: xlqy_core::tr!("单宠灵泉露"),
            tier: GachaTier::Growth,
            _count: 1,
            passive: xlqy_core::tr!("为单只宠物注入 24h 灵泉（随宠物交易转移）"),
        },
        PrizeSlot {
            index: 2,
            short_label: xlqy_core::tr!("冬之仙子"),
            canonical_item: xlqy_core::tr!("冬之仙子"),
            tier: GachaTier::Mythic,
            _count: 1,
            passive: xlqy_core::tr!("致命免死无敌 3 秒并回血 35%（冷却 180 秒），减伤 10%"),
        },
        PrizeSlot {
            index: 3,
            short_label: xlqy_core::tr!("仙灵兽"),
            canonical_item: xlqy_core::tr!("仙灵兽"),
            tier: GachaTier::Rare,
            _count: 1,
            passive: xlqy_core::tr!("珍稀灵兽 · 高攻速敏捷助战，单宠灵泉可继承"),
        },
        PrizeSlot {
            index: 4,
            short_label: xlqy_core::tr!("雪刃虎"),
            canonical_item: xlqy_core::tr!("雪刃虎"),
            tier: GachaTier::Mythic,
            _count: 1,
            passive: xlqy_core::tr!("攻击 22% 触发 60% 范围溅射，附带 5% 攻击吸血"),
        },
        PrizeSlot {
            index: 5,
            short_label: xlqy_core::tr!("兽魂石×2"),
            canonical_item: xlqy_core::tr!("兽魂石"),
            tier: GachaTier::Growth,
            _count: 2,
            passive: xlqy_core::tr!("宠物资质突破与觉醒核心消耗材料"),
        },
        PrizeSlot {
            index: 6,
            short_label: xlqy_core::tr!("哮天犬"),
            canonical_item: xlqy_core::tr!("哮天犬"),
            tier: GachaTier::Rare,
            _count: 1,
            passive: xlqy_core::tr!("珍稀灵兽 · 追猎破防，华中手打追击利器"),
        },
        PrizeSlot {
            index: 7,
            short_label: xlqy_core::tr!("经验丹×2"),
            canonical_item: xlqy_core::tr!("宠物经验丹"),
            tier: GachaTier::Growth,
            _count: 2,
            passive: xlqy_core::tr!("快速提升出战宠物等级与基础成长属性"),
        },
        PrizeSlot {
            index: 8,
            short_label: xlqy_core::tr!("金猪"),
            canonical_item: xlqy_core::tr!("金猪"),
            tier: GachaTier::Mythic,
            _count: 1,
            passive: xlqy_core::tr!("击杀金钱 +25%，装备回收金钱 +15%，装备掉率 +10%"),
        },
        PrizeSlot {
            index: 9,
            short_label: xlqy_core::tr!("噬炎鸟"),
            canonical_item: xlqy_core::tr!("噬炎鸟"),
            tier: GachaTier::Rare,
            _count: 1,
            passive: xlqy_core::tr!("珍稀灵兽 · 烈焰法术群攻，清图效率出众"),
        },
        PrizeSlot {
            index: 10,
            short_label: xlqy_core::tr!("启娴仙子"),
            canonical_item: xlqy_core::tr!("启娴仙子"),
            tier: GachaTier::Mythic,
            _count: 1,
            passive: xlqy_core::tr!("五行攻击 +12%，技能冷却 -10%，每秒回蓝 2%"),
        },
        PrizeSlot {
            index: 11,
            short_label: xlqy_core::tr!("忠诚卷轴"),
            canonical_item: xlqy_core::tr!("宠物忠诚卷轴"),
            tier: GachaTier::Growth,
            _count: 1,
            passive: xlqy_core::tr!("恢复并锁定宠物满忠诚度，防止战斗叛逃"),
        },
        PrizeSlot {
            index: 12,
            short_label: xlqy_core::tr!("高乐"),
            canonical_item: xlqy_core::tr!("高乐"),
            tier: GachaTier::Mythic,
            _count: 1,
            passive: xlqy_core::tr!("全属性 +8%，移速 +12%，个人掉落保底推进 +30%"),
        },
        PrizeSlot {
            index: 13,
            short_label: xlqy_core::tr!("幻月兔"),
            canonical_item: xlqy_core::tr!("幻月兔精灵"),
            tier: GachaTier::Rare,
            _count: 1,
            passive: xlqy_core::tr!("珍稀灵兽 · 灵巧闪避与月华回灵"),
        },
        PrizeSlot {
            index: 14,
            short_label: xlqy_core::tr!("5万钱"),
            canonical_item: xlqy_core::tr!("钱袋(5万)"),
            tier: GachaTier::Growth,
            _count: 1,
            passive: xlqy_core::tr!("直接入账 5万 钱（0% 税全服自由流通）"),
        },
        PrizeSlot {
            index: 15,
            short_label: xlqy_core::tr!("熊猫"),
            canonical_item: xlqy_core::tr!("熊猫"),
            tier: GachaTier::Rare,
            _count: 1,
            passive: xlqy_core::tr!("珍稀灵兽 · 厚血稳防，单刷 Boss 护主好帮手"),
        },
    ]
}

/// Six Mythic passive rows shown in the 「奖池概率」 disclosure modal.
pub fn mythic_passive_rows() -> [(&'static str, &'static str); 6] {
    let slots = wheel_slots();
    [
        (slots[0].canonical_item, slots[0].passive),
        (slots[4].canonical_item, slots[4].passive),
        (slots[2].canonical_item, slots[2].passive),
        (slots[10].canonical_item, slots[10].passive),
        (slots[8].canonical_item, slots[8].passive),
        (slots[12].canonical_item, slots[12].passive),
    ]
}

/// Resolve any server-rolled reward item name to its 16-slot perimeter index.
pub fn resolve_slot_for_outcome(item_name: &str, tier: u8) -> usize {
    let slots = wheel_slots();
    if let Some(s) = slots
        .iter()
        .find(|s| s.canonical_item == item_name || s.short_label == item_name)
    {
        return s.index;
    }
    if item_name == xlqy_core::tr!("极品高乐") {
        return 12;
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

/// Return the passive or flavor subtitle for a rolled item name.
pub fn passive_for_item(item_name: &str, tier: u8) -> &'static str {
    if item_name == xlqy_core::tr!("极品高乐") {
        return xlqy_core::tr!("全属性 +11%，移速 +12%，个人掉落保底推进 +30%");
    }
    let slots = wheel_slots();
    if let Some(s) = slots
        .iter()
        .find(|s| s.canonical_item == item_name || s.short_label == item_name)
    {
        return s.passive;
    }
    match GachaTier::from_u8(tier) {
        GachaTier::Mythic => xlqy_core::tr!("传世神兽 · 携带专属战斗与打宝被动，可绑定单宠灵泉"),
        GachaTier::Rare => xlqy_core::tr!("珍稀灵兽 · 经典仙侠战宠，支持单宠灵泉与自由交易"),
        GachaTier::Growth => xlqy_core::tr!("灵兽养成实用补给，已自动收入无限背包"),
    }
}

/// Resolved runtime texture URI + optional UV crop (for multi-frame sprite sheets).
pub struct ResolvedSprite {
    pub uri: String,
    pub uv: Option<([f32; 2], [f32; 2])>,
}

/// Resolve a runtime texture URL for a gacha item/pet from `world.item_defs` or
/// verified static asset paths (zero original art committed to git).
pub fn resolve_icon_sprite(world: &WorldSnapshot, item_name: &str) -> Option<ResolvedSprite> {
    if item_name == xlqy_core::tr!("钱袋(5万)") {
        return Some(ResolvedSprite {
            uri: crate::static_asset_url("assets/ui/items/icon-gold_f001.png"),
            uv: None,
        });
    }
    if item_name == xlqy_core::tr!("齐天大圣") {
        // 齐天大圣 uses its standing spritesheet (frame 0 facing forward, 3200×1920).
        return Some(ResolvedSprite {
            uri: crate::static_asset_url("assets/pets/sheets/8abbeaddd52b631a49d3.png"),
            uv: Some(([0.02703, 0.00885], [0.07734, 0.09271])),
        });
    }
    let lookup = |needle: &str| {
        world
            .item_defs
            .iter()
            .find(|d| d.name == needle && !d.visual_asset_id.is_empty())
            .map(|d| ResolvedSprite {
                uri: crate::asset_url(&d.visual_asset_id),
                uv: None,
            })
    };
    if let Some(sp) = lookup(item_name) {
        return Some(sp);
    }
    if item_name == xlqy_core::tr!("单宠灵泉露") {
        if let Some(sp) = lookup(xlqy_core::tr!("灵泉露")) {
            return Some(sp);
        }
    }
    if item_name == xlqy_core::tr!("极品高乐") {
        if let Some(sp) = lookup(xlqy_core::tr!("高乐")) {
            return Some(sp);
        }
    }
    None
}
