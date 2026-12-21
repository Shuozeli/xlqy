//! XLQY 3.0 Rust Native Desktop & Web WASM pure UI state, views, and helpers.
//!
//! Platform-agnostic (zero Bevy/DOM dependencies), shared directly by both
//! Rust Native Desktop (`xlqy-bevy`) and Web WASM, and covered by deterministic
//! structural snapshot tests.

/// Format a `u64` amount of single currency 「钱」 into Chinese `亿 / 万 / 千`.
pub fn format_money_zh(amount: u64) -> String {
    if amount == 0 {
        return "0".to_string();
    }
    let yi = amount / 100_000_000;
    let rem_yi = amount % 100_000_000;
    let wan = rem_yi / 10_000;
    let rem_wan = rem_yi % 10_000;
    let qian = rem_wan / 1_000;
    let tail = rem_wan % 1_000;
    let mut out = String::new();
    if yi > 0 {
        out.push_str(&format!("{yi}亿"));
    }
    if wan > 0 {
        out.push_str(&format!("{wan}万"));
    }
    if qian > 0 {
        out.push_str(&format!("{qian}千"));
    }
    if tail > 0 {
        out.push_str(&format!("{tail}"));
    }
    out
}

/// Format an integer with ASCII thousands commas (e.g. `99960` -> `"99,960"`).
pub fn format_money_commas(mut n: u64) -> String {
    if n == 0 {
        return "0".to_string();
    }
    let mut parts = Vec::new();
    while n > 0 {
        if n >= 1000 {
            parts.push(format!("{:03}", n % 1000));
        } else {
            parts.push(format!("{n}"));
        }
        n /= 1000;
    }
    parts.reverse();
    parts.join(",")
}

/// Compact, bounded-width money readout for tight HUD/bag/shop slots so text
/// never overflows its recessed box at any magnitude from `0` to `u64::MAX`:
/// - `< 10_000_000` (under 1000万): exact commas (`99,960`, `1,250,000`)
/// - `10_000_000..100_000_000`: compact `万` (`1234.56万`, `5000万`)
/// - `100_000_000..1_000_000_000_000`: compact `亿/万` (`1亿2345万`, `1亿`)
/// - `>= 1_000_000_000_000`: compact `万亿` (`1.23万亿`)
pub fn format_compact_money_zh(amount: u64) -> String {
    if amount < 10_000_000 {
        return format_money_commas(amount);
    }
    if amount < 100_000_000 {
        let wan = amount / 10_000;
        let rem_hundreds = (amount % 10_000) / 100; // 2 decimal places of 万
        return if rem_hundreds == 0 {
            crate::tr!("{}万", wan)
        } else if rem_hundreds % 10 == 0 {
            crate::tr!("{}.{}万", wan, rem_hundreds / 10)
        } else {
            crate::tr!("{}.{:02}万", wan, rem_hundreds)
        };
    }
    if amount < 1_000_000_000_000 {
        let yi = amount / 100_000_000;
        let wan = (amount % 100_000_000) / 10_000;
        return if wan == 0 {
            crate::tr!("{}亿", yi)
        } else {
            crate::tr!("{}亿{}万", yi, wan)
        };
    }
    let wanyi = amount / 1_000_000_000_000;
    let frac = (amount % 1_000_000_000_000) / 10_000_000_000; // 2 decimal places of 万亿
    if frac == 0 {
        crate::tr!("{}万亿", wanyi)
    } else if frac % 10 == 0 {
        crate::tr!("{}.{}万亿", wanyi, frac / 10)
    } else {
        crate::tr!("{}.{:02}万亿", wanyi, frac)
    }
}

/// RGB tier color for 「钱」 magnitudes (plain / 千 / 万 / 亿).
pub fn money_tier_rgb(amount: u64) -> [u8; 3] {
    if amount >= 100_000_000 {
        [255, 143, 61] // 亿档：橙金高亮
    } else if amount >= 10_000 {
        [236, 198, 116] // 万档：明金
    } else if amount >= 1_000 {
        [242, 235, 184] // 千档：浅金
    } else {
        [245, 240, 227] // 常规白
    }
}

/// Live Chinese readout shown next to a stall price input box so players never
/// miscount zeros (e.g. `"150000000"` -> `"1亿5000万 钱"`).
pub fn stall_price_input_readout(raw_input: &str) -> String {
    let trimmed = raw_input.trim();
    if trimmed.is_empty() {
        return "请输入单价（钱）".to_string();
    }
    match trimmed.parse::<u64>() {
        Ok(val) => format!("{} 钱（0% 交易税）", format_money_zh(val)),
        Err(_) => "价格格式无效".to_string(),
    }
}

/// XLQY 3.0 retired-feature visibility flags (hides 藏珍阁, 元宝, 洗练石, 离线挂机).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct V3FeatureVisibility {
    pub show_cash_shop: bool,
    pub show_yuanbao: bool,
    pub show_permanent_refine_tab: bool,
    pub show_shard_direct_forge_tab: bool,
    pub show_offline_afk: bool,
    pub show_stall_global_search: bool,
}

impl Default for V3FeatureVisibility {
    fn default() -> Self {
        Self {
            show_cash_shop: true,
            show_yuanbao: false,
            show_permanent_refine_tab: false,
            show_shard_direct_forge_tab: false,
            show_offline_afk: false,
            show_stall_global_search: false,
        }
    }
}

// ---------------------------------------------------------------------------
// 1. Infinite Dual-Region Bag UI State & Projection
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum V3BagTab {
    Equipment,
    Items,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum V3ItemCategory {
    All,
    Equipment,
    Materials,
    Potions,
    GemsTalismans,
    ScrollsTokens,
    PetsMounts,
    QuestItems,
    /// Uncategorized misc items (wire code 5). Shown under `全部`, never labeled 「外观」.
    Misc,
}

impl V3ItemCategory {
    pub const ALL_TABS: [Self; 8] = [
        Self::All,
        Self::Equipment,
        Self::Materials,
        Self::Potions,
        Self::GemsTalismans,
        Self::ScrollsTokens,
        Self::PetsMounts,
        Self::QuestItems,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => crate::tr!("全部"),
            Self::Equipment => crate::tr!("装备"),
            Self::Materials => crate::tr!("材料"),
            Self::Potions => crate::tr!("丹药"),
            Self::GemsTalismans => crate::tr!("宝石"),
            Self::ScrollsTokens => crate::tr!("卷轴"),
            Self::PetsMounts => crate::tr!("宠骑"),
            Self::QuestItems => crate::tr!("任务"),
            Self::Misc => crate::tr!("杂物"),
        }
    }

    pub fn short_label(self) -> &'static str {
        self.label()
    }
}

/// Authoritative client-side classifier matching the server's `v3::bag::categorize_item`
/// across typed `ItemKind` and item-name heuristics so unified bag filters classify
/// equipment, materials, potions, gems, scrolls, pets/mounts, and quest items accurately.
pub fn classify_bag_item(name: &str, kind: crate::ItemKind) -> V3ItemCategory {
    use crate::ItemKind;
    match kind {
        ItemKind::Weapon
        | ItemKind::Hat
        | ItemKind::Adorn
        | ItemKind::Cloth
        | ItemKind::Wrist
        | ItemKind::Shoes
        | ItemKind::Ring => return V3ItemCategory::Equipment,
        ItemKind::Pet | ItemKind::Mount => return V3ItemCategory::PetsMounts,
        ItemKind::Task => return V3ItemCategory::QuestItems,
        ItemKind::Gem | ItemKind::Charm => return V3ItemCategory::GemsTalismans,
        ItemKind::Food | ItemKind::PetFood => return V3ItemCategory::Potions,
        ItemKind::Material => return V3ItemCategory::Materials,
        _ => {}
    }
    let has = |needle: &str| name.contains(needle);
    if has(crate::tr!("卷轴")) || has(crate::tr!("令牌")) || has(crate::tr!("天兽令")) {
        return V3ItemCategory::ScrollsTokens;
    }
    if has(crate::tr!("宝石"))
        || has(crate::tr!("碎片"))
        || has(crate::tr!("符"))
        || has(crate::tr!("灵羽"))
        || has(crate::tr!("强化保护"))
        || has(crate::tr!("灵泉露"))
        || has(crate::tr!("兽魂石"))
    {
        return V3ItemCategory::GemsTalismans;
    }
    if has(crate::tr!("仙子"))
        || has(crate::tr!("灵兽"))
        || has(crate::tr!("神兽"))
        || has(crate::tr!("雪刃虎"))
        || has(crate::tr!("金猪"))
        || has(crate::tr!("齐天大圣"))
        || has(crate::tr!("高乐"))
        || has(crate::tr!("玉莲"))
        || has(crate::tr!("玄凰"))
        || has(crate::tr!("天灵焰"))
        || has(crate::tr!("云晶雀"))
        || has(crate::tr!("化神剑"))
        || has(crate::tr!("烟波浩淼"))
        || name == crate::tr!("乌龟")
    {
        return V3ItemCategory::PetsMounts;
    }
    if has(crate::tr!("丹"))
        || has(crate::tr!("雪莲"))
        || has(crate::tr!("宠粮"))
        || has(crate::tr!("药"))
        || has(crate::tr!("露"))
    {
        return V3ItemCategory::Potions;
    }
    if has(crate::tr!("矿"))
        || has(crate::tr!("灵石"))
        || has(crate::tr!("草"))
        || has(crate::tr!("木"))
        || has(crate::tr!("妖骨"))
        || has(crate::tr!("兽皮"))
        || has(crate::tr!("甲片"))
        || has(crate::tr!("精华"))
        || has(crate::tr!("丝"))
        || has(crate::tr!("骨"))
        || has(crate::tr!("皮"))
        || has(crate::tr!("胆"))
        || has(crate::tr!("羽"))
    {
        return V3ItemCategory::Materials;
    }
    if has(crate::tr!("任务"))
        || has(crate::tr!("书信"))
        || has(crate::tr!("订单"))
        || has(crate::tr!("手帕"))
        || has(crate::tr!("树苗"))
    {
        return V3ItemCategory::QuestItems;
    }
    V3ItemCategory::Misc
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiAffixLine {
    pub id: String,
    pub label: String,
    pub value: i32,
    pub unit: String,
    pub is_gold: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UiEquipEntry {
    pub item_uid: u64,
    pub name: String,
    pub slot_kind: u8,
    /// 0=凡, 1=法, 2=宝, 3=仙, 4=神
    pub tier: u8,
    pub level: u16,
    pub enhance_stars: u8,
    pub affixes: Vec<UiAffixLine>,
    pub enchant_label: Option<String>,
    pub enchant_remaining_secs: u64,
}

/// Bit 5 marks an explicitly configured `tier_mask` (matching server `v3::equipment`).
pub const TIER_MASK_EXPLICIT: u8 = 1 << 5;
pub const ALL_TIERS_MASK: u8 = 0b0001_1111;
pub const ALL_SLOTS_MASK: u16 = 0b0111_1111;

pub const CANONICAL_AFFIX_IDS: [&str; 8] = [
    "attack_pct",
    "defense_pct",
    "max_hp_pct",
    "hp_regen",
    "lifesteal",
    "crit_rate",
    "wuxing_atk",
    "wuxing_def",
];

pub fn canonical_affix_specs() -> [(&'static str, &'static str); 8] {
    [
        ("attack_pct", crate::tr!("攻击%")),
        ("defense_pct", crate::tr!("防御%")),
        ("max_hp_pct", crate::tr!("气血%")),
        ("hp_regen", crate::tr!("回血")),
        ("lifesteal", crate::tr!("吸血")),
        ("crit_rate", crate::tr!("暴击")),
        ("wuxing_atk", crate::tr!("五行攻")),
        ("wuxing_def", crate::tr!("五行防")),
    ]
}

pub fn canonical_slot_labels() -> [&'static str; 7] {
    [
        crate::tr!("武器"),
        crate::tr!("头盔"),
        crate::tr!("项链"),
        crate::tr!("衣服"),
        crate::tr!("护腕"),
        crate::tr!("戒指"),
        crate::tr!("靴子"),
    ]
}

pub fn canonical_affix_bit(affix_id: &str) -> Option<u32> {
    CANONICAL_AFFIX_IDS
        .iter()
        .position(|id| *id == affix_id)
        .map(|idx| 1u32 << idx)
}

pub fn canonical_equip_slot_bit(slot_kind: u8, name: &str) -> u16 {
    if name.contains('佩') || name.contains('玉') || name.contains('链') || name.contains('翠') {
        return 1 << 2;
    }
    if name.contains('剑')
        || name.contains('刃')
        || name.contains('刀')
        || name.contains('枪')
        || name.contains('杖')
        || name.contains('棍')
        || name.contains('扇')
    {
        return 1 << 0;
    }
    if name.contains('盔') || name.contains('冠') || name.contains('帽') || name.contains('钗') {
        return 1 << 1;
    }
    if name.contains('袍')
        || name.contains('甲')
        || name.contains('衣')
        || name.contains('衫')
        || name.contains('铠')
    {
        return 1 << 3;
    }
    if name.contains('腕') || name.contains('手') || name.contains('镯') {
        return 1 << 4;
    }
    if name.contains('戒') || name.contains('环') {
        return 1 << 5;
    }
    if name.contains('靴') || name.contains('鞋') || name.contains('履') {
        return 1 << 6;
    }
    match slot_kind {
        0 | 7 => 1 << 0,
        1 => 1 << 1,
        3 => 1 << 2,
        2 => 1 << 3,
        4 => 1 << 4,
        6 => 1 << 5,
        5 => 1 << 6,
        _ => 1 << 0,
    }
}

/// Composable multi-dimensional equipment filter rule mirroring server `EquipFilterRule` 1:1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiEquipFilterRule {
    pub auto_recycle: bool,
    /// `0` = Any (OR), `1` = All (AND)
    pub match_mode: u8,
    /// Explicit 5-bit tier mask (bits 0..4 = 凡/法/宝/仙/神) OR'd with `TIER_MASK_EXPLICIT`.
    pub tier_mask: u8,
    /// Slot bitmask (bits 0..6: 武器/头盔/项链/衣服/护腕/戒指/靴子). `0` = all slots.
    pub slot_mask: u16,
    pub min_level: u16,
    pub min_affixes: u8,
    pub min_gold_affixes: u8,
    pub affix_mask: u32,
    pub affix_match_all: bool,
    pub affix_require_gold: bool,
    pub protect_enchanted: bool,
    pub protect_enhanced: bool,
}

impl Default for UiEquipFilterRule {
    fn default() -> Self {
        Self::preset_keep_immortal_plus()
    }
}

impl UiEquipFilterRule {
    pub fn tier_mask_from_min(min_tier: u8) -> u8 {
        let mut mask = 0u8;
        for t in (min_tier.min(4))..5 {
            mask |= 1u8 << t;
        }
        TIER_MASK_EXPLICIT | mask
    }

    pub fn effective_tier_mask(&self) -> u8 {
        if (self.tier_mask & TIER_MASK_EXPLICIT) != 0 {
            self.tier_mask & ALL_TIERS_MASK
        } else if self.tier_mask != 0 {
            self.tier_mask & ALL_TIERS_MASK
        } else {
            0b0001_1000 // Immortal + Divine fallback
        }
    }

    pub fn lowest_checked_tier(&self) -> u8 {
        let m = self.effective_tier_mask();
        for t in 0u8..5 {
            if (m & (1u8 << t)) != 0 {
                return t;
            }
        }
        4
    }

    /// Preset: 全收 (keep all 5 tiers, auto-recycle off).
    pub fn preset_keep_all() -> Self {
        Self {
            auto_recycle: false,
            match_mode: 0,
            tier_mask: TIER_MASK_EXPLICIT | ALL_TIERS_MASK,
            slot_mask: 0,
            min_level: 0,
            min_affixes: 0,
            min_gold_affixes: 0,
            affix_mask: 0,
            affix_match_all: false,
            affix_require_gold: false,
            protect_enchanted: true,
            protect_enhanced: true,
        }
    }

    /// Preset: 留极品词条 (keep 仙/神 OR >=1 gold affix OR >=3 affixes).
    pub fn preset_keep_gold_affix() -> Self {
        Self {
            auto_recycle: true,
            match_mode: 0,
            tier_mask: TIER_MASK_EXPLICIT | 0b0001_1000,
            slot_mask: 0,
            min_level: 0,
            min_affixes: 3,
            min_gold_affixes: 1,
            affix_mask: 0,
            affix_match_all: false,
            affix_require_gold: false,
            protect_enchanted: true,
            protect_enhanced: true,
        }
    }

    /// Preset: 留仙神 (keep 仙/神 OR >=1 gold affix).
    pub fn preset_keep_immortal_plus() -> Self {
        Self {
            auto_recycle: false,
            match_mode: 0,
            tier_mask: TIER_MASK_EXPLICIT | 0b0001_1000,
            slot_mask: 0,
            min_level: 0,
            min_affixes: 3,
            min_gold_affixes: 1,
            affix_mask: 0,
            affix_match_all: false,
            affix_require_gold: false,
            protect_enchanted: true,
            protect_enhanced: true,
        }
    }

    /// Preset: 只留神器 (AND mode, Divine tier only, keeps enchanted/enhanced).
    pub fn preset_divine_only() -> Self {
        Self {
            auto_recycle: true,
            match_mode: 1,
            tier_mask: TIER_MASK_EXPLICIT | (1 << 4),
            slot_mask: 0,
            min_level: 0,
            min_affixes: 0,
            min_gold_affixes: 0,
            affix_mask: 0,
            affix_match_all: false,
            affix_require_gold: false,
            protect_enchanted: true,
            protect_enhanced: true,
        }
    }
}

/// Pure client-side mirror of server `should_keep_equipment` for live bag preview.
pub fn should_keep_ui_equip(item: &UiEquipEntry, rule: &UiEquipFilterRule) -> bool {
    if rule.protect_enchanted && (item.enchant_label.is_some() || item.enchant_remaining_secs > 0) {
        return true;
    }
    if rule.protect_enhanced && item.enhance_stars > 0 {
        return true;
    }
    if rule.slot_mask != 0 {
        let bit = canonical_equip_slot_bit(item.slot_kind, &item.name);
        if (rule.slot_mask & bit) == 0 {
            return false;
        }
    }
    if rule.min_level > 0 && item.level < rule.min_level {
        return false;
    }

    let effective_tiers = rule.effective_tier_mask();
    let tier_bit = 1u8 << item.tier.min(4);
    let tier_enabled = effective_tiers != 0;
    let tier_ok = (effective_tiers & tier_bit) != 0;

    let affix_cnt_enabled = rule.min_affixes > 0;
    let affix_cnt_ok = item.affixes.len() >= usize::from(rule.min_affixes);

    let gold_cnt_enabled = rule.min_gold_affixes > 0;
    let gold_cnt_ok = item.gold_count() >= usize::from(rule.min_gold_affixes);

    let wanted_mask = rule.affix_mask;
    let wanted_enabled = wanted_mask != 0;
    let wanted_ok = if !wanted_enabled {
        false
    } else {
        let mut matched = 0u32;
        for a in &item.affixes {
            if rule.affix_require_gold && !a.is_gold {
                continue;
            }
            if let Some(bit) = canonical_affix_bit(&a.id) {
                if (wanted_mask & bit) != 0 {
                    matched |= bit;
                }
            }
        }
        if rule.affix_match_all {
            (matched & wanted_mask) == wanted_mask
        } else {
            matched != 0
        }
    };

    if rule.match_mode == 1 {
        if tier_enabled && !tier_ok {
            return false;
        }
        if affix_cnt_enabled && !affix_cnt_ok {
            return false;
        }
        if gold_cnt_enabled && !gold_cnt_ok {
            return false;
        }
        if wanted_enabled && !wanted_ok {
            return false;
        }
        true
    } else {
        (tier_enabled && tier_ok)
            || (affix_cnt_enabled && affix_cnt_ok)
            || (gold_cnt_enabled && gold_cnt_ok)
            || (wanted_enabled && wanted_ok)
    }
}

/// Returns `(kept_count, recycled_count)` over `equips` for live filter preview.
pub fn preview_filter_counts(equips: &[UiEquipEntry], rule: &UiEquipFilterRule) -> (usize, usize) {
    let kept = equips.iter().filter(|e| should_keep_ui_equip(e, rule)).count();
    (kept, equips.len().saturating_sub(kept))
}

impl UiEquipEntry {
    pub fn gold_count(&self) -> usize {
        self.affixes.iter().filter(|a| a.is_gold).count()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiStackEntry {
    pub item_uid: u64,
    pub name: String,
    pub category: V3ItemCategory,
    pub quantity: u64,
    pub pet_spring_remaining_secs: u64,
    pub mount_affixes: Vec<UiAffixLine>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiEquipFilterState {
    pub auto_recycle_enabled: bool,
    pub min_tier: u8,
    pub min_affixes: usize,
    pub min_gold_affixes: usize,
    pub required_affix_id: Option<String>,
    pub only_enchanted: bool,
    pub keyword: String,
}

impl Default for UiEquipFilterState {
    fn default() -> Self {
        Self {
            auto_recycle_enabled: false,
            min_tier: 0,
            min_affixes: 0,
            min_gold_affixes: 0,
            required_affix_id: None,
            only_enchanted: false,
            keyword: String::new(),
        }
    }
}

/// Filter equipment rows in the infinite Equipment Bag UI.
pub fn filter_equip_entries<'a>(
    entries: &'a [UiEquipEntry],
    f: &UiEquipFilterState,
) -> Vec<&'a UiEquipEntry> {
    entries
        .iter()
        .filter(|e| {
            if e.tier < f.min_tier {
                return false;
            }
            if e.affixes.len() < f.min_affixes {
                return false;
            }
            if e.gold_count() < f.min_gold_affixes {
                return false;
            }
            if let Some(ref req) = f.required_affix_id {
                if !e.affixes.iter().any(|a| &a.id == req) {
                    return false;
                }
            }
            if f.only_enchanted && e.enchant_remaining_secs == 0 {
                return false;
            }
            if !f.keyword.is_empty()
                && !e.name.contains(&f.keyword)
                && !e.affixes.iter().any(|a| a.label.contains(&f.keyword))
            {
                return false;
            }
            true
        })
        .collect()
}

/// Filter categorized stack items in the infinite Item Bag UI.
pub fn filter_stack_entries<'a>(
    entries: &'a [UiStackEntry],
    category: V3ItemCategory,
    keyword: &str,
) -> Vec<&'a UiStackEntry> {
    entries
        .iter()
        .filter(|i| {
            if category != V3ItemCategory::All && i.category != category {
                return false;
            }
            if !keyword.is_empty() && !i.name.contains(keyword) {
                return false;
            }
            true
        })
        .collect()
}

// ---------------------------------------------------------------------------
// 2. HUD 「天时灵气看板」, 「秘境卷轴」, 「天兽令」轮盘, 通天塔周榜
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct SkyBoardUiView {
    pub period_label: String,
    pub equip_drop_mult: f64,
    pub gold_affix_mult: f64,
    pub rare_drop_mult: f64,
    pub tide_maps: Vec<(String, [i32; 2])>,
    pub next_rotation_secs: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretRealmOptionView {
    pub id: String,
    pub label: String,
    pub map_name: String,
    pub entry_fee: u64,
    pub entry_fee_zh: String,
    pub affordable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GachaOutcomeUiView {
    /// `0` = 成长补给 (Growth), `1` = 珍稀灵兽 (Rare), `2` = 传世神兽 (Mythic)
    pub tier: u8,
    pub item_name: String,
    pub count: u32,
    pub triggered_hard_pity: bool,
    pub mythic_pity_after: u32,
    pub rare_pity_after: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GachaWheelUiView {
    pub token_count: u64,
    pub mythic_pity: u32,
    pub mythic_hard_pity: u32,
    pub rare_pity: u32,
    pub rare_hard_pity: u32,
    pub last_reward: Option<String>,
    /// Monotonically incremented by the server on every completed pull or 10-pull.
    pub pull_seq: u64,
    /// Structured outcomes of the most recent pull (`len == 1`) or 10-pull (`len == 10`).
    pub last_batch: Vec<GachaOutcomeUiView>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TowerRankRowUiView {
    pub rank: u32,
    pub player_name: String,
    pub profession: String,
    pub highest_floor: u32,
    pub clear_time_secs: u64,
    pub weekly_reward_preview: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiTitleEntry {
    pub id: String,
    pub name: String,
    /// `1` 打宝首领 / `2` 副本周榜 / `3` 宠骑收集 / `4` 经商生活 / `5` 成长社交
    pub category: u8,
    /// `0` 凡 / `1` 法 / `2` 宝 / `3` 仙 / `4` 神
    pub tier: u8,
    pub description: String,
    pub condition_text: String,
    pub bonus_summary: String,
    pub owned: bool,
    pub equipped: bool,
    pub timed: bool,
    pub expires_remaining_secs: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiTitleMilestone {
    pub required_count: u32,
    pub label: String,
    pub bonus_summary: String,
    pub reached: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DailyCapUiView {
    pub key: String,
    pub label: String,
    pub used: u32,
    pub limit: u32,
}

/// Typed XLQY 3.0 client→server binary FlatBuffers action (`C2sV3Action`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum V3ActionRequest {
    Status,
    SecretRealmTravel(String),
    GachaPull,
    GachaPull10,
    OneClickRecycle,
    /// Recycle a single equipment piece in `equip_bag` by `item_uid`.
    RecycleSingleEquip(u64),
    /// Summon/equip a pet or mount from the V3 Infinite Vault (`item_bag`) by `item_uid`.
    SummonV3Pet(u64),
    UpdateEquipFilter {
        min_tier: u8,
        min_affixes: u8,
        min_gold_affixes: u8,
    },
    /// Save full composable multi-dimensional equipment filter rule.
    UpdateEquipFilterRule(UiEquipFilterRule),
    TierUpgrade(u64),
    TempEnchant24h {
        item_uid: u64,
        enchant_id: String,
    },
    TowerChallenge,
    /// Equip an owned title overhead by ID, or pass `""` to hide the overhead title.
    EquipTitle(String),
    /// Move a V3 Infinite Equipment Bag item (`item_uid`) onto the player's stall (`SlotRef::Sale`).
    ListEquipToStall(u64),
    /// Move a tradable V3 Infinite Vault stack item (`item_name`, `quantity`, 0 = up to 99) onto the player's stall.
    ListStackToStall {
        item_name: String,
        quantity: u64,
    },
    /// Instant 「灵气滤鼎」 seawater-filter purification (`batches == 0` means filter all).
    FilterPurify {
        recipe_id: String,
        batches: u64,
    },
    /// Player alchemy / pharmacy / talisman / repair-kit crafting.
    AlchemyCraft {
        recipe_id: String,
        batches: u64,
    },
    /// 0-money pure-material equipment repair (`"all"` or `"tier:<0..4>"`).
    MaterialRepair(String),
    /// Teleport to the entrance of a Land Scroll map (`土地卷轴`, entrance-only).
    LandScrollTravel(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CombatPowerUiView {
    pub total_cp: u64,
    pub offense_score: u64,
    pub survival_score: u64,
    pub gear_score: u64,
    pub pet_score: u64,
    pub mount_title_score: u64,
    pub realm_label: String,
    pub advice: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MapRecUiView {
    pub map_name: String,
    pub track_code: u8,
    pub difficulty_tier: u8,
    pub tier_label: String,
    pub recommended_cp_min: u64,
    pub recommended_cp_optimal: u64,
    /// `0=轻松割草`, `1=黄金推荐`, `2=越级高压`, `3=极度危险`
    pub status_code: u8,
    pub equip_drop_mult_x100: u32,
    pub gold_affix_mult_x100: u32,
    pub rare_drop_mult_x100: u32,
    pub material_tier_label: String,
    pub land_scroll_selectable: bool,
    pub entrance_x: u16,
    pub entrance_y: u16,
}

/// Authoritative XLQY 3.0 server→client state decoded from `S2cV3State`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct V3LiveState {
    pub ok: bool,
    pub message: String,
    pub sky_board: Option<SkyBoardUiView>,
    pub realm_options: Vec<SecretRealmOptionView>,
    pub gacha: Option<GachaWheelUiView>,
    pub equips: Vec<UiEquipEntry>,
    pub items: Vec<UiStackEntry>,
    pub filter_min_tier: u8,
    pub filter_min_affixes: u8,
    pub filter_min_gold_affixes: u8,
    pub tower_ranks: Vec<TowerRankRowUiView>,
    pub titles: Vec<UiTitleEntry>,
    pub title_milestones: Vec<UiTitleMilestone>,
    pub equipped_title_id: String,
    pub equipped_title_name: String,
    pub equipped_title_tier: u8,
    pub title_owned_count: u32,
    pub title_total_bonus_summary: String,
    pub daily_caps: Vec<DailyCapUiView>,
    pub combat_power: Option<CombatPowerUiView>,
    pub map_recommendations: Vec<MapRecUiView>,
    /// Server-driven modal open trigger (`0=none`, `1=SecretRealm`, `2=Gacha`).
    pub open_sheet: u8,
    /// Client-assigned monotonic sequence counter incremented on each received frame.
    pub state_seq: u64,
    pub filter_rule: UiEquipFilterRule,
}

// ---------------------------------------------------------------------------
// 3. Clickable Chat Coordinates (Same-Map Walk-Only, Never Direct Teleport)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiChatCoord {
    pub map_name: String,
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiChatCoordClickResult {
    WalkTo { x: i32, y: i32 },
    UseLandScrollHint(String),
}

pub fn parse_chat_coords(line: &str) -> Vec<UiChatCoord> {
    let mut out = Vec::new();
    let mut rest = line;
    while let Some(open) = rest.find('[') {
        rest = &rest[open + 1..];
        let Some(close) = rest.find(']') else { break };
        let inside = &rest[..close];
        if let (Some(lp), Some(rp)) = (inside.find('('), inside.rfind(')')) {
            if rp > lp {
                let map_name = inside[..lp].trim();
                let mut parts = inside[lp + 1..rp].split(',').map(|s| s.trim());
                if let (Some(xs), Some(ys)) = (parts.next(), parts.next()) {
                    if let (Ok(x), Ok(y)) = (xs.parse::<i32>(), ys.parse::<i32>()) {
                        if !map_name.is_empty() {
                            out.push(UiChatCoord {
                                map_name: map_name.to_string(),
                                x,
                                y,
                            });
                        }
                    }
                }
            }
        }
        rest = &rest[close + 1..];
    }
    out
}

pub fn click_chat_coord(current_map: &str, coord: &UiChatCoord) -> UiChatCoordClickResult {
    if current_map == coord.map_name {
        UiChatCoordClickResult::WalkTo {
            x: coord.x,
            y: coord.y,
        }
    } else {
        UiChatCoordClickResult::UseLandScrollHint(format!(
            "请先用土地卷轴传至「{}」门口，再点击坐标自动寻路",
            coord.map_name
        ))
    }
}

/// Format remaining countdown for 24h enchant or pet-bound 灵泉 tooltips.
pub fn format_remaining_duration_zh(secs: u64) -> String {
    if secs == 0 {
        return "已过期".to_string();
    }
    let days = secs / 86_400;
    let hours = (secs % 86_400) / 3_600;
    let mins = (secs % 3_600) / 60;
    if days > 0 {
        format!("剩余 {days}天{hours}小时")
    } else if hours > 0 {
        format!("剩余 {hours}小时{mins}分")
    } else {
        format!("剩余 {mins}分")
    }
}

#[cfg(test)]
mod snapshot_tests {
    use super::*;

    #[test]
    fn snapshot_v3_feature_visibility_and_money_formatting() {
        let vis = V3FeatureVisibility::default();
        assert!(vis.show_cash_shop);
        assert!(!vis.show_yuanbao);
        assert!(!vis.show_permanent_refine_tab);
        assert!(!vis.show_shard_direct_forge_tab);
        assert!(!vis.show_offline_afk);
        assert!(!vis.show_stall_global_search);

        assert_eq!(stall_price_input_readout("150000000"), "1亿5000万 钱（0% 交易税）");
        assert_eq!(stall_price_input_readout("300000"), "30万 钱（0% 交易税）");
        assert_eq!(money_tier_rgb(150_000_000), [255, 143, 61]);
        assert_eq!(format_remaining_duration_zh(82_800), "剩余 23小时0分");
    }

    #[test]
    fn snapshot_infinite_bag_filtering_and_chat_walk_only() {
        let equips = vec![
            UiEquipEntry {
                item_uid: 1,
                name: "青铜剑".into(),
                slot_kind: 7,
                tier: 0,
                level: 50,
                enhance_stars: 0,
                affixes: vec![UiAffixLine {
                    id: "lifesteal".into(),
                    label: "攻击吸血".into(),
                    value: 6,
                    unit: "%".into(),
                    is_gold: true,
                }],
                enchant_label: Some("破军 +4%".into()),
                enchant_remaining_secs: 43_200,
            },
            UiEquipEntry {
                item_uid: 2,
                name: "普通铁剑".into(),
                slot_kind: 7,
                tier: 0,
                level: 50,
                enhance_stars: 0,
                affixes: vec![],
                enchant_label: None,
                enchant_remaining_secs: 0,
            },
        ];
        let filter = UiEquipFilterState {
            min_gold_affixes: 1,
            only_enchanted: true,
            ..Default::default()
        };
        let filtered = filter_equip_entries(&equips, &filter);
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].item_uid, 1);

        let coords = parse_chat_coords("【世界Boss】「武当魔尊」刷新于 [武当山 (1280, 960)]！");
        assert_eq!(coords.len(), 1);
        assert_eq!(
            click_chat_coord("武当山", &coords[0]),
            UiChatCoordClickResult::WalkTo { x: 1280, y: 960 }
        );
        assert!(matches!(
            click_chat_coord("杭州城", &coords[0]),
            UiChatCoordClickResult::UseLandScrollHint(_)
        ));
    }

    #[test]
    fn classify_bag_item_covers_equipment_and_all_item_categories_without_cosmetics() {
        use crate::ItemKind;
        assert_eq!(classify_bag_item("幽冥剑", ItemKind::Weapon), V3ItemCategory::Equipment);
        assert_eq!(classify_bag_item("龙麟圣铠", ItemKind::Cloth), V3ItemCategory::Equipment);
        assert_eq!(classify_bag_item("启缘银戒", ItemKind::Ring), V3ItemCategory::Equipment);
        assert_eq!(classify_bag_item("一级矿藏", ItemKind::Material), V3ItemCategory::Materials);
        assert_eq!(classify_bag_item("妖骨", ItemKind::Obj), V3ItemCategory::Materials);
        assert_eq!(classify_bag_item("强化宝石", ItemKind::Gem), V3ItemCategory::GemsTalismans);
        assert_eq!(classify_bag_item("神器碎片", ItemKind::Obj), V3ItemCategory::GemsTalismans);
        assert_eq!(classify_bag_item("血灵丹", ItemKind::Food), V3ItemCategory::Potions);
        assert_eq!(classify_bag_item("经验丹", ItemKind::Obj), V3ItemCategory::Potions);
        assert_eq!(classify_bag_item("土地卷轴", ItemKind::Obj), V3ItemCategory::ScrollsTokens);
        assert_eq!(classify_bag_item("天兽令", ItemKind::Obj), V3ItemCategory::ScrollsTokens);
        assert_eq!(classify_bag_item("仙灵兽", ItemKind::Pet), V3ItemCategory::PetsMounts);
        assert_eq!(classify_bag_item("化神剑", ItemKind::Mount), V3ItemCategory::PetsMounts);
        assert_eq!(classify_bag_item("良缘的书信", ItemKind::Task), V3ItemCategory::QuestItems);
        assert_eq!(classify_bag_item("特制鞭炮", ItemKind::Obj), V3ItemCategory::Misc);
        for tab in V3ItemCategory::ALL_TABS {
            assert!(!tab.label().contains("外观"), "no cosmetics tab allowed");
            assert!(!tab.short_label().contains("外观"), "no cosmetics short label allowed");
        }
    }
}
