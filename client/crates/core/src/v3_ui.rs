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
    Materials,
    GemsTalismans,
    Potions,
    ScrollsTokens,
    CosmeticsMisc,
    PetsMounts,
    QuestItems,
}

impl V3ItemCategory {
    pub const ALL_TABS: [Self; 8] = [
        Self::All,
        Self::Materials,
        Self::GemsTalismans,
        Self::Potions,
        Self::ScrollsTokens,
        Self::CosmeticsMisc,
        Self::PetsMounts,
        Self::QuestItems,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "全部",
            Self::Materials => "材料与矿药",
            Self::GemsTalismans => "宝石与符纸",
            Self::Potions => "丹药与补给",
            Self::ScrollsTokens => "卷轴与令牌",
            Self::CosmeticsMisc => "外观与杂货",
            Self::PetsMounts => "宠物与坐骑",
            Self::QuestItems => "任务物品",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::All => crate::tr!("全部"),
            Self::Materials => crate::tr!("材料"),
            Self::GemsTalismans => crate::tr!("宝石"),
            Self::Potions => crate::tr!("丹药"),
            Self::ScrollsTokens => crate::tr!("卷轴"),
            Self::CosmeticsMisc => crate::tr!("外观"),
            Self::PetsMounts => crate::tr!("宠骑"),
            Self::QuestItems => crate::tr!("任务"),
        }
    }
}

/// Authoritative client-side classifier matching the server's `v3::bag::classify_item_category`
/// across both typed `ItemKind` and item-name heuristics so native bag pages and the infinite
/// V3 vault filter identically across all 7 categories.
pub fn classify_bag_item(name: &str, kind: crate::ItemKind) -> V3ItemCategory {
    use crate::ItemKind;
    match kind {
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
    V3ItemCategory::CosmeticsMisc
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiAffixLine {
    pub id: String,
    pub label: String,
    pub value: i32,
    pub unit: String,
    pub is_gold: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiEquipEntry {
    pub item_uid: u64,
    pub name: String,
    pub slot_kind: u8,
    /// 0=凡, 1=法, 2=宝, 3=仙, 4=神
    pub tier: u8,
    pub affixes: Vec<UiAffixLine>,
    pub enchant_label: Option<String>,
    pub enchant_remaining_secs: u64,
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
    fn classify_bag_item_covers_all_seven_categories() {
        use crate::ItemKind;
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
        assert_eq!(classify_bag_item("特制鞭炮", ItemKind::Obj), V3ItemCategory::CosmeticsMisc);
    }
}
