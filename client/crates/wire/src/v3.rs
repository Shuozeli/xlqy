//! `v3.fbs` ⇄ `xlqy_core::v3_ui`: binary FlatBuffers codec for live XLQY 3.0
//! gameplay actions (`C2sV3Action`) and authoritative state (`S2cV3State`).

use xlqy_core::v3_ui::{
    format_money_zh, CombatPowerUiView, DailyCapUiView, GachaOutcomeUiView, GachaWheelUiView,
    MapRecUiView, SecretRealmOptionView, SkyBoardUiView, TowerRankRowUiView, UiAffixLine,
    UiEquipEntry, UiEquipFilterRule, UiStackEntry, UiTitleEntry, UiTitleMilestone,
    V3ActionRequest, V3ItemCategory, V3LiveState,
};

use crate::proto::wrapper::xlqy3::proto as p;

/// Whether an `S2cKind::Other` discriminant is an `S2cV3State` frame.
pub fn is_v3_kind(kind: u8) -> bool {
    kind == p::AnyS2c::S2cV3State.0
}

/// Encode a size-prefixed `C2sWrapper { C2sV3Action }` binary FlatBuffers frame.
pub fn encode_v3_action(action: &V3ActionRequest) -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::with_capacity(128);
    let mut filter_rule: Option<&UiEquipFilterRule> = None;
    let (kind, param_str, param_u64, min_tier, min_affixes, min_gold_affixes) = match action {
        V3ActionRequest::Status => (p::V3ActionKind::Status, "", 0, 0, 0, 0),
        V3ActionRequest::SecretRealmTravel(id) => {
            (p::V3ActionKind::SecretRealmTravel, id.as_str(), 0, 0, 0, 0)
        }
        V3ActionRequest::GachaPull => (p::V3ActionKind::GachaPull, "", 0, 0, 0, 0),
        V3ActionRequest::GachaPull10 => (p::V3ActionKind::GachaPull10, "", 0, 0, 0, 0),
        V3ActionRequest::OneClickRecycle => (p::V3ActionKind::OneClickRecycle, "", 0, 0, 0, 0),
        V3ActionRequest::RecycleSingleEquip(uid) => {
            (p::V3ActionKind::OneClickRecycle, "", *uid, 0, 0, 0)
        }
        V3ActionRequest::SummonV3Pet(uid) => {
            (p::V3ActionKind::Status, "summon_pet", *uid, 0, 0, 0)
        }
        V3ActionRequest::UpdateEquipFilter {
            min_tier,
            min_affixes,
            min_gold_affixes,
        } => (
            p::V3ActionKind::UpdateEquipFilter,
            "",
            0,
            *min_tier,
            *min_affixes,
            *min_gold_affixes,
        ),
        V3ActionRequest::UpdateEquipFilterRule(rule) => {
            filter_rule = Some(rule);
            (
                p::V3ActionKind::UpdateEquipFilter,
                "",
                0,
                rule.lowest_checked_tier(),
                rule.min_affixes,
                rule.min_gold_affixes,
            )
        }
        V3ActionRequest::TierUpgrade(uid) => (p::V3ActionKind::TierUpgrade, "", *uid, 0, 0, 0),
        V3ActionRequest::TempEnchant24h {
            item_uid,
            enchant_id,
        } => (
            p::V3ActionKind::TempEnchant24h,
            enchant_id.as_str(),
            *item_uid,
            0,
            0,
            0,
        ),
        V3ActionRequest::TowerChallenge => (p::V3ActionKind::TowerChallenge, "", 0, 0, 0, 0),
        V3ActionRequest::EquipTitle(id) => (p::V3ActionKind::EquipTitle, id.as_str(), 0, 0, 0, 0),
        V3ActionRequest::ListEquipToStall(uid) => {
            (p::V3ActionKind::ListEquipToStall, "", *uid, 0, 0, 0)
        }
        V3ActionRequest::ListStackToStall {
            item_name,
            quantity,
        } => (
            p::V3ActionKind::ListStackToStall,
            item_name.as_str(),
            *quantity,
            0,
            0,
            0,
        ),
        V3ActionRequest::FilterPurify { recipe_id, batches } => (
            p::V3ActionKind::FilterPurify,
            recipe_id.as_str(),
            *batches,
            0,
            0,
            0,
        ),
        V3ActionRequest::AlchemyCraft { recipe_id, batches } => (
            p::V3ActionKind::AlchemyCraft,
            recipe_id.as_str(),
            *batches,
            0,
            0,
            0,
        ),
        V3ActionRequest::MaterialRepair(target) => (
            p::V3ActionKind::MaterialRepair,
            target.as_str(),
            0,
            0,
            0,
            0,
        ),
        V3ActionRequest::LandScrollTravel(map_name) => (
            p::V3ActionKind::LandScrollTravel,
            map_name.as_str(),
            0,
            0,
            0,
            0,
        ),
    };
    let param_str = b.create_string(param_str);
    let body = p::C2sV3Action::create(
        &mut b,
        &p::C2sV3ActionArgs {
            action: kind,
            param_str: Some(param_str),
            param_u64,
            min_tier,
            min_affixes,
            min_gold_affixes,
            filter_auto_recycle: filter_rule.is_some_and(|r| r.auto_recycle),
            filter_match_mode: filter_rule.map_or(0, |r| r.match_mode),
            filter_tier_mask: filter_rule.map_or(0, |r| r.tier_mask),
            filter_slot_mask: filter_rule.map_or(0, |r| r.slot_mask),
            filter_min_level: filter_rule.map_or(0, |r| r.min_level),
            filter_affix_mask: filter_rule.map_or(0, |r| r.affix_mask),
            filter_affix_match_all: filter_rule.is_some_and(|r| r.affix_match_all),
            filter_affix_require_gold: filter_rule.is_some_and(|r| r.affix_require_gold),
            filter_protect_enchanted: filter_rule.map_or(true, |r| r.protect_enchanted),
            filter_protect_enhanced: filter_rule.map_or(true, |r| r.protect_enhanced),
        },
    );
    let wrapper = p::C2sWrapper::create(
        &mut b,
        &p::C2sWrapperArgs {
            msg_type: p::AnyC2s::C2sV3Action,
            msg: Some(body.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}

fn text(v: Option<&str>) -> String {
    v.unwrap_or_default().to_owned()
}

fn map_category(code: u8) -> V3ItemCategory {
    match code {
        1 => V3ItemCategory::Materials,
        2 => V3ItemCategory::GemsTalismans,
        3 => V3ItemCategory::Potions,
        4 => V3ItemCategory::ScrollsTokens,
        5 => V3ItemCategory::Misc,
        6 => V3ItemCategory::PetsMounts,
        7 => V3ItemCategory::QuestItems,
        _ => V3ItemCategory::Misc,
    }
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
    let equips = st
        .equips()
        .map(|v| {
            v.iter()
                .map(|e| {
                    let enc = text(e.enchant_label());
                    UiEquipEntry {
                        item_uid: e.item_uid(),
                        name: text(e.name()),
                        slot_kind: e.slot_kind(),
                        tier: e.tier(),
                        level: e.level(),
                        enhance_stars: e.enhance_stars(),
                        affixes: e
                            .affixes()
                            .map(|av| {
                                av.iter()
                                    .map(|a| UiAffixLine {
                                        id: text(a.stat_id()),
                                        label: text(a.label()),
                                        value: a.value(),
                                        unit: String::new(),
                                        is_gold: a.gold(),
                                    })
                                    .collect()
                            })
                            .unwrap_or_default(),
                        enchant_label: (!enc.is_empty()).then_some(enc),
                        enchant_remaining_secs: e.enchant_remaining_secs(),
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    let items = st
        .items()
        .map(|v| {
            v.iter()
                .map(|it| UiStackEntry {
                    item_uid: it.item_uid(),
                    name: text(it.name()),
                    category: map_category(it.category()),
                    quantity: it.quantity(),
                    pet_spring_remaining_secs: it.pet_spring_remaining_secs(),
                    mount_affixes: Vec::new(),
                })
                .collect()
        })
        .unwrap_or_default();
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
        equips,
        items,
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
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_category_matches_all_seven_canonical_wire_codes() {
        assert_eq!(map_category(1), V3ItemCategory::Materials);
        assert_eq!(map_category(2), V3ItemCategory::GemsTalismans);
        assert_eq!(map_category(3), V3ItemCategory::Potions);
        assert_eq!(map_category(4), V3ItemCategory::ScrollsTokens);
        assert_eq!(map_category(5), V3ItemCategory::Misc);
        assert_eq!(map_category(6), V3ItemCategory::PetsMounts);
        assert_eq!(map_category(7), V3ItemCategory::QuestItems);
        // Unknown codes fall back to Misc so items never vanish from the unified bag.
        assert_eq!(map_category(0), V3ItemCategory::Misc);
        assert_eq!(map_category(99), V3ItemCategory::Misc);
    }
}
