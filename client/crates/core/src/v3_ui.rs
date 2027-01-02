//! XLQY 3.0 Rust Native Desktop & Web WASM pure UI state, views, and helpers.
//!
//! Platform-agnostic (zero Bevy/DOM dependencies), shared directly by both
//! Rust Native Desktop (`xlqy-bevy`) and Web WASM, and covered by deterministic
//! structural snapshot tests.

mod actions;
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
pub mod wardrobe;
pub mod wardrobe_preview;
mod workshop;
pub use actions::V3ActionRequest;
pub use bag::{
    category_sort_rank, classify_bag_item, equip_slot_order, material_tier_rank, V3ItemCategory,
};
pub use coords::{UiChatCoord, UiChatCoordClickResult, click_chat_coord, parse_chat_coords};
pub use enchant::{enchant_effect_text, enchants, Enchant, ENCHANT_COSTS};
pub use equip_rule::{
    affix_line_bit, canonical_affix_bit, canonical_affix_specs, canonical_equip_slot_kind_bit,
    canonical_item_kind_bit, canonical_slot_labels, is_bag_filter_equipment,
    preview_bag_filter_counts, should_keep_bag_item, UiEquipFilterRule, ALL_SLOTS_MASK,
    ALL_TIERS_MASK, CANONICAL_AFFIX_IDS, TIER_MASK_EXPLICIT,
};
pub use forge::{Forge, ForgeCast};
pub use gacha::{gacha_hint, gacha_rates, mythic_passive_rows, passive_for_item, resolve_slot_for_outcome, wheel_slots, GachaTier, PrizeSlot};
pub use money::{format_compact_money_zh, format_money_commas, format_money_zh, money_tier_rgb, stall_price_input_readout};
pub use recipes::{alchemy_recipes, filter_recipes, repair_tiers, shop_note, AlchemyRecipeUi, FilterRecipeUi, RepairTierUi};
pub use tables::{CATALYST_ITEM, DAILY_CAPS, DOUBLE_CHANCE_PCT};
pub use wardrobe::{
    aura_tint_label, aura_tint_rgb_u8, aura_tint_rgba, cloth_tier_label, effect_class_label,
    mount_folder_for_profession, mounts_for_profession, wardrobe_pets, weapon_tier_label,
    WardrobeExclusiveUiView, WardrobePetDef, WardrobeUiState, COSMETIC_HIDE,
    STANDARD_AURA_TINT_IDS, WIRE_CLASS_HIDE,
};
pub use wardrobe_preview::{
    pet_transmog_nameplate_tag, pet_transmog_strip_tag, pet_transmog_target_subline,
    WardrobePreviewDiff, WardrobePreviewDraft,
};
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
pub struct TimedRealmTierView {
    pub minutes: u32,
    pub fee: u64,
    pub fee_zh: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretRealmOptionView {
    pub id: String,
    pub label: String,
    pub map_name: String,
    pub entry_fee: u64,
    pub entry_fee_zh: String,
    pub affordable: bool,
    pub timed_tiers: Vec<TimedRealmTierView>,
    pub active_remaining_secs: u64,
}

/// The server appends new entries for older six-row clients. Group the new
/// cave with the other training maps on both the desktop/web and phone UIs.
pub fn ordered_realms(options: &[SecretRealmOptionView]) -> Vec<&SecretRealmOptionView> {
    let mut rows: Vec<_> = options.iter().collect();
    if let Some(index) = rows.iter().position(|o| o.id == "wuxing_3f") {
        let cave = rows.remove(index);
        let after_trial = rows.iter().position(|o| o.id == "trial_illusion");
        rows.insert(after_trial.map_or(index, |i| i + 1), cave);
    }
    rows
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
    pub wardrobe: Option<WardrobeUiState>,
    /// Active timed secret-realm HUD info (`""` when outside timed realms).
    pub active_timed_realm_map: String,
    pub active_timed_realm_remaining_secs: u64,
}

/// Format remaining seconds as `HH:MM:SS` for the timed secret-realm HUD badge.
pub fn format_hms_countdown(secs: u64) -> String {
    let h = secs / 3_600;
    let m = (secs % 3_600) / 60;
    let s = secs % 60;
    format!("{h:02}:{m:02}:{s:02}")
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
mod snapshot_tests;
