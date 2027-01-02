//! `v3.fbs` ⇄ `xlqy_core::v3_ui`: binary FlatBuffers codec for live XLQY 3.0
//! gameplay actions (`C2sV3Action`) and authoritative state (`S2cV3State`).

use xlqy_core::v3_ui::{
    format_money_zh, CombatPowerUiView, DailyCapUiView, GachaOutcomeUiView, GachaWheelUiView,
    MapRecUiView, SecretRealmOptionView, SkyBoardUiView, TimedRealmTierView, TowerRankRowUiView,
    UiEquipFilterRule, UiTitleEntry, UiTitleMilestone, V3ActionRequest, V3LiveState,
    WardrobeExclusiveUiView, WardrobeUiState,
};

use crate::proto::wrapper::xlqy3::proto as p;

mod encode;
pub use encode::encode_v3_action;

/// Whether an `S2cKind::Other` discriminant is an `S2cV3State` frame.
pub fn is_v3_kind(kind: u8) -> bool {
    kind == p::AnyS2c::S2cV3State.0
}

fn text(v: Option<&str>) -> String {
    v.unwrap_or_default().to_owned()
}

/// Decode a size-prefixed `S2cWrapper { S2cV3State }` frame.
pub fn decode_v3_frame(frame: &[u8]) -> Option<V3LiveState> {
    let w = flatbuffers::size_prefixed_root::<p::S2cWrapper>(frame).ok()?;
    let st = w.msg_as_s2c_v3_state()?;
    let tide_maps = st
        .tide_maps()
        .map(|v| {
            v.iter()
                .map(|t| (text(t.map_name()), [i32::from(t.x()), i32::from(t.y())]))
                .collect()
        })
        .unwrap_or_default();
    let sky_board = Some(SkyBoardUiView {
        period_label: text(st.period_label()),
        equip_drop_mult: st.equip_drop_mult(),
        gold_affix_mult: st.gold_affix_mult(),
        rare_drop_mult: st.rare_drop_mult(),
        tide_maps,
        next_rotation_secs: st.next_rotation_secs(),
    });
    let realm_options = st
        .realm_options()
        .map(|v| {
            v.iter()
                .map(|r| SecretRealmOptionView {
                    id: text(r.id()),
                    label: text(r.label()),
                    map_name: text(r.map_name()),
                    entry_fee: r.entry_fee(),
                    entry_fee_zh: format_money_zh(r.entry_fee()),
                    affordable: true,
                    timed_tiers: r
                        .timed_tiers()
                        .map(|tv| {
                            tv.iter()
                                .map(|t| TimedRealmTierView {
                                    minutes: t.minutes(),
                                    fee: t.fee(),
                                    fee_zh: format_money_zh(t.fee()),
                                    label: text(t.label()),
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                    active_remaining_secs: r.active_remaining_secs(),
                })
                .collect()
        })
        .unwrap_or_default();
    let last = text(st.last_gacha_reward());
    let last_batch = st
        .gacha_batch_results()
        .map(|v| {
            v.iter()
                .map(|o| GachaOutcomeUiView {
                    tier: o.tier(),
                    item_name: text(o.item_name()),
                    count: o.count(),
                    triggered_hard_pity: o.triggered_hard_pity(),
                    mythic_pity_after: o.mythic_pity_after(),
                    rare_pity_after: o.rare_pity_after(),
                })
                .collect()
        })
        .unwrap_or_default();
    let gacha = Some(GachaWheelUiView {
        token_count: st.token_count(),
        mythic_pity: st.mythic_pity(),
        mythic_hard_pity: st.mythic_hard_pity(),
        rare_pity: st.rare_pity(),
        rare_hard_pity: st.rare_hard_pity(),
        last_reward: (!last.is_empty()).then_some(last),
        pull_seq: st.gacha_pull_seq(),
        last_batch,
    });
    let tower_ranks = st
        .tower_ranks()
        .map(|v| {
            v.iter()
                .map(|r| TowerRankRowUiView {
                    rank: r.rank(),
                    player_name: text(r.player_name()),
                    profession: text(r.profession()),
                    highest_floor: r.highest_floor(),
                    clear_time_secs: u64::from(r.clear_time_secs()),
                    weekly_reward_preview: text(r.weekly_reward_preview()),
                })
                .collect()
        })
        .unwrap_or_default();
    let titles = st
        .titles()
        .map(|v| {
            v.iter()
                .map(|t| UiTitleEntry {
                    id: text(t.id()),
                    name: text(t.name()),
                    category: t.category(),
                    tier: t.tier(),
                    description: text(t.description()),
                    condition_text: text(t.condition_text()),
                    bonus_summary: text(t.bonus_summary()),
                    owned: t.owned(),
                    equipped: t.equipped(),
                    timed: t.timed(),
                    expires_remaining_secs: t.expires_remaining_secs(),
                })
                .collect()
        })
        .unwrap_or_default();
    let title_milestones = st
        .title_milestones()
        .map(|v| {
            v.iter()
                .map(|m| UiTitleMilestone {
                    required_count: m.required_count(),
                    label: text(m.label()),
                    bonus_summary: text(m.bonus_summary()),
                    reached: m.reached(),
                })
                .collect()
        })
        .unwrap_or_default();

    let daily_caps = st
        .daily_caps()
        .map(|v| {
            v.iter()
                .map(|c| DailyCapUiView {
                    key: text(c.key()),
                    label: text(c.label()),
                    used: c.used(),
                    limit: c.limit(),
                })
                .collect()
        })
        .unwrap_or_default();

    let combat_power = st.combat_power().map(|cp| CombatPowerUiView {
        total_cp: cp.total_cp(),
        offense_score: cp.offense_score(),
        survival_score: cp.survival_score(),
        gear_score: cp.gear_score(),
        pet_score: cp.pet_score(),
        mount_title_score: cp.mount_title_score(),
        realm_label: text(cp.realm_label()),
        advice: text(cp.advice()),
    });

    let map_recommendations = st
        .map_recommendations()
        .map(|v| {
            v.iter()
                .map(|m| MapRecUiView {
                    map_name: text(m.map_name()),
                    track_code: m.track_code(),
                    difficulty_tier: m.difficulty_tier(),
                    tier_label: text(m.tier_label()),
                    recommended_cp_min: m.recommended_cp_min(),
                    recommended_cp_optimal: m.recommended_cp_optimal(),
                    status_code: m.status_code(),
                    equip_drop_mult_x100: m.equip_drop_mult_x100(),
                    gold_affix_mult_x100: m.gold_affix_mult_x100(),
                    rare_drop_mult_x100: m.rare_drop_mult_x100(),
                    material_tier_label: text(m.material_tier_label()),
                    land_scroll_selectable: m.land_scroll_selectable(),
                    entrance_x: m.entrance_x(),
                    entrance_y: m.entrance_y(),
                })
                .collect()
        })
        .unwrap_or_default();

    Some(V3LiveState {
        ok: st.ok(),
        message: text(st.message()),
        sky_board,
        realm_options,
        gacha,
        filter_min_tier: st.filter_min_tier(),
        filter_min_affixes: st.filter_min_affixes(),
        filter_min_gold_affixes: st.filter_min_gold_affixes(),
        tower_ranks,
        titles,
        title_milestones,
        equipped_title_id: text(st.equipped_title_id()),
        equipped_title_name: text(st.equipped_title_name()),
        equipped_title_tier: st.equipped_title_tier(),
        title_owned_count: st.title_owned_count(),
        title_total_bonus_summary: text(st.title_total_bonus_summary()),
        daily_caps,
        combat_power,
        map_recommendations,
        open_sheet: st.open_sheet(),
        state_seq: 0,
        filter_rule: UiEquipFilterRule {
            auto_recycle: st.filter_auto_recycle(),
            match_mode: st.filter_match_mode(),
            tier_mask: if st.filter_tier_mask() != 0 {
                st.filter_tier_mask()
            } else {
                UiEquipFilterRule::tier_mask_from_min(st.filter_min_tier())
            },
            slot_mask: st.filter_slot_mask(),
            min_level: st.filter_min_level(),
            min_affixes: st.filter_min_affixes(),
            min_gold_affixes: st.filter_min_gold_affixes(),
            affix_mask: st.filter_affix_mask(),
            affix_match_all: st.filter_affix_match_all(),
            affix_require_gold: st.filter_affix_require_gold(),
            protect_enchanted: st.filter_protect_enchanted(),
            protect_enhanced: st.filter_protect_enhanced(),
        },
        wardrobe: st.wardrobe().map(|w| WardrobeUiState {
            cloth_override: w.cloth_override(),
            weapon_override: w.weapon_override(),
            mount_override: w.mount_override(),
            cloth_class_override: w.cloth_class_override(),
            weapon_class_override: w.weapon_class_override(),
            aura_tint: w.aura_tint(),
            pet_skin_override: text(w.pet_skin_override()),
            owned_exclusives: w
                .owned_exclusives()
                .map(|v| v.iter().map(str::to_owned).collect())
                .unwrap_or_default(),
            cloth_price: w.cloth_price(),
            weapon_price: w.weapon_price(),
            mount_price: w.mount_price(),
            cloth_aura_price: w.cloth_aura_price(),
            weapon_glow_price: w.weapon_glow_price(),
            aura_tint_price: w.aura_tint_price(),
            pet_standard_price: w.pet_standard_price(),
            pet_mythic_price: w.pet_mythic_price(),
            exclusives: w
                .exclusives()
                .map(|v| {
                    v.iter()
                        .map(|e| WardrobeExclusiveUiView {
                            id: text(e.id()),
                            name: text(e.name()),
                            description: text(e.description()),
                            price_money: e.price_money(),
                            aura_tint_id: e.aura_tint_id(),
                            cloth_aura_class: e.cloth_aura_class(),
                            owned: e.owned(),
                        })
                        .collect()
                })
                .unwrap_or_default(),
        }),
        active_timed_realm_map: text(st.active_timed_realm_map()),
        active_timed_realm_remaining_secs: st.active_timed_realm_remaining_secs(),
    })
}
