//! XLQY 3.0 Rust Native Desktop & Web WASM pure UI state, views, and helpers.
//!
//! Platform-agnostic (zero Bevy/DOM dependencies), shared directly by both
//! Rust Native Desktop (`xlqy-bevy`) and Web WASM, and covered by deterministic
//! structural snapshot tests.

mod bag;
mod coords;
mod enchant;
mod equip_rule;
mod forge;
mod gacha;
mod money;
mod recipes;
#[cfg(test)] pub(crate) mod rules_tests;
mod tables;
mod workshop;
pub use bag::{UiAffixLine, UiEquipEntry, UiEquipFilterState, UiStackEntry, V3BagTab, V3ItemCategory, category_sort_rank, classify_bag_item, equip_slot_order, filter_equip_entries, filter_stack_entries, material_tier_rank, ordered_equips, ordered_stacks};
pub use coords::{UiChatCoord, UiChatCoordClickResult, click_chat_coord, parse_chat_coords};
pub use enchant::{enchant_effect_text, enchants, Enchant, ENCHANT_COSTS};
pub use equip_rule::{ALL_SLOTS_MASK, ALL_TIERS_MASK, CANONICAL_AFFIX_IDS, TIER_MASK_EXPLICIT, UiEquipFilterRule, canonical_affix_bit, canonical_affix_specs, canonical_equip_slot_bit, canonical_slot_labels, preview_filter_counts, should_keep_ui_equip};
pub use forge::{Forge, ForgeCast};
pub use gacha::{gacha_hint, gacha_rates, mythic_passive_rows, passive_for_item, resolve_slot_for_outcome, wheel_slots, GachaTier, PrizeSlot};
pub use money::{format_compact_money_zh, format_money_commas, format_money_zh, money_tier_rgb, stall_price_input_readout};
pub use recipes::{alchemy_recipes, filter_recipes, repair_tiers, shop_note, AlchemyRecipeUi, FilterRecipeUi, RepairTierUi};
pub use tables::{CATALYST_ITEM, DAILY_CAPS, DOUBLE_CHANCE_PCT};
pub use workshop::{
    count_item, enchant_request, enchant_state, inlay_cost, inlay_gems, workshop_rows, InlayGem,
    WorkshopKind, WorkshopRow, WorkshopTarget, APTITUDE_COSTS, APTITUDE_PCTS, MOUNT_TIER_COSTS,
};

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
    TempEnchant24h {
        item_uid: u64,
        enchant_id: String,
    },
    /// The same for an ordinary item: `<enchantment>@equip:<n>` or
    /// `<enchantment>@bag:<n>`.
    TempEnchantOrdinary(String),
    /// Put on a piece from 3.0's own bag (`item_uid`).
    WearEquipment(u64),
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
    /// Clear a transformed body (`ChangeBody`/`SetBody`, high byte 1..=6).
    RevertBody,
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

/// The map the guide puts first: the strongest one that fits and that a scroll
/// leads to.
pub fn best_map(maps: &[MapRecUiView]) -> Option<&MapRecUiView> {
    let fits = |map: &&MapRecUiView| map.status_code == 1;
    maps.iter()
        .rev()
        .find(|map| fits(map) && map.land_scroll_selectable)
        .or_else(|| maps.iter().find(fits))
        .or_else(|| maps.first())
}

/// 0 全部, 1 华中, 2 华东, 3 秘境.
pub fn map_in_filter(map: &MapRecUiView, filter: u8) -> bool {
    match filter {
        1 => map.track_code == 2,
        2 => map.track_code == 1,
        3 => map.track_code == 3,
        _ => true,
    }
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

/// Format remaining countdown for 24h enchant or pet-bound 灵泉 tooltips.
pub fn format_remaining_duration_zh(secs: u64) -> String {
    if secs == 0 {
        return crate::tr!("已过期").to_string();
    }
    let days = secs / 86_400;
    let hours = (secs % 86_400) / 3_600;
    let mins = (secs % 3_600) / 60;
    if days > 0 {
        crate::tr!(fmt "剩余 {days}天{hours}小时")
    } else if hours > 0 {
        crate::tr!(fmt "剩余 {hours}小时{mins}分")
    } else {
        crate::tr!(fmt "剩余 {mins}分")
    }
}

#[cfg(test)]
mod english_tests;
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
