//! Binary FlatBuffers codec for `schema/protocol/v3.fbs` (`C2sV3Action` / `S2cV3State`).
//! Zero JSON on the wire; all frames are size-prefixed `C2sWrapper` / `S2cWrapper`.

use crate::{models::C2sMsg, proto::wrapper::xlqy3::proto as p};
use anyhow::{anyhow, Result};
use flatbuffers::{FlatBufferBuilder, UnionWIPOffset, WIPOffset};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[repr(u8)]
pub enum V3ActionKind {
    #[default]
    Status = 0,
    SecretRealmTravel = 1,
    GachaPull = 2,
    OneClickRecycle = 3,
    UpdateEquipFilter = 4,
    TierUpgrade = 5,
    TempEnchant24h = 6,
    TowerChallenge = 7,
    EquipTitle = 8,
    GachaPull10 = 9,
    ListEquipToStall = 10,
    ListStackToStall = 11,
    FilterPurify = 12,
    AlchemyCraft = 13,
    MaterialRepair = 14,
    LandScrollTravel = 15,
}

impl V3ActionKind {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::Status),
            1 => Some(Self::SecretRealmTravel),
            2 => Some(Self::GachaPull),
            3 => Some(Self::OneClickRecycle),
            4 => Some(Self::UpdateEquipFilter),
            5 => Some(Self::TierUpgrade),
            6 => Some(Self::TempEnchant24h),
            7 => Some(Self::TowerChallenge),
            8 => Some(Self::EquipTitle),
            9 => Some(Self::GachaPull10),
            10 => Some(Self::ListEquipToStall),
            11 => Some(Self::ListStackToStall),
            12 => Some(Self::FilterPurify),
            13 => Some(Self::AlchemyCraft),
            14 => Some(Self::MaterialRepair),
            15 => Some(Self::LandScrollTravel),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct V3TideMapWire {
    pub map_name: String,
    pub x: u16,
    pub y: u16,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct V3RealmOptionWire {
    pub id: String,
    pub label: String,
    pub map_name: String,
    pub entry_fee: u64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct V3AffixWire {
    pub stat_id: String,
    pub label: String,
    pub value: i32,
    pub gold: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct V3EquipItemWire {
    pub item_uid: u64,
    pub name: String,
    pub slot_kind: u8,
    pub tier: u8,
    pub affixes: Vec<V3AffixWire>,
    pub enchant_label: String,
    pub enchant_remaining_secs: u64,
    pub level: u16,
    pub enhance_stars: u8,
}

/// Composable multi-dimensional equipment filter wire payload (`C2sV3Action` & `S2cV3State`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct V3EquipFilterWire {
    pub auto_recycle: bool,
    pub match_mode: u8,
    pub tier_mask: u8,
    pub slot_mask: u16,
    pub min_level: u16,
    pub affix_mask: u32,
    pub affix_match_all: bool,
    pub affix_require_gold: bool,
    pub protect_enchanted: bool,
    pub protect_enhanced: bool,
}

impl Default for V3EquipFilterWire {
    fn default() -> Self {
        Self {
            auto_recycle: false,
            match_mode: 0,
            tier_mask: 0,
            slot_mask: 0,
            min_level: 0,
            affix_mask: 0,
            affix_match_all: false,
            affix_require_gold: false,
            protect_enchanted: true,
            protect_enhanced: true,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct V3StackItemWire {
    pub item_uid: u64,
    pub name: String,
    pub category: u8,
    pub quantity: u64,
    pub pet_spring_remaining_secs: u64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct V3TowerRankRowWire {
    pub rank: u32,
    pub player_name: String,
    pub profession: String,
    pub highest_floor: u32,
    pub clear_time_secs: u32,
    pub weekly_reward_preview: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct V3TitleEntryWire {
    pub id: String,
    pub name: String,
    pub category: u8,
    pub tier: u8,
    pub description: String,
    pub condition_text: String,
    pub bonus_summary: String,
    pub owned: bool,
    pub equipped: bool,
    pub timed: bool,
    pub expires_remaining_secs: u64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct V3TitleMilestoneWire {
    pub required_count: u32,
    pub label: String,
    pub bonus_summary: String,
    pub reached: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct V3GachaOutcomeWire {
    /// `0` = 成长补给 (Growth), `1` = 珍稀灵兽 (Rare), `2` = 传世神兽 (Mythic)
    pub tier: u8,
    pub item_name: String,
    pub count: u32,
    pub triggered_hard_pity: bool,
    pub mythic_pity_after: u32,
    pub rare_pity_after: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct V3DailyCapWire {
    pub key: String,
    pub label: String,
    pub used: u32,
    pub limit: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct V3CombatPowerWire {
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
pub struct V3MapRecWire {
    pub map_name: String,
    pub track_code: u8,
    pub difficulty_tier: u8,
    pub tier_label: String,
    pub recommended_cp_min: u64,
    pub recommended_cp_optimal: u64,
    pub status_code: u8,
    pub equip_drop_mult_x100: u32,
    pub gold_affix_mult_x100: u32,
    pub rare_drop_mult_x100: u32,
    pub material_tier_label: String,
    pub land_scroll_selectable: bool,
    pub entrance_x: u16,
    pub entrance_y: u16,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct V3StateWire {
    pub ok: bool,
    pub message: String,
    pub period_label: String,
    pub equip_drop_mult: f64,
    pub gold_affix_mult: f64,
    pub rare_drop_mult: f64,
    pub tide_maps: Vec<V3TideMapWire>,
    pub next_rotation_secs: u64,
    pub realm_options: Vec<V3RealmOptionWire>,
    pub token_count: u64,
    pub mythic_pity: u32,
    pub mythic_hard_pity: u32,
    pub rare_pity: u32,
    pub rare_hard_pity: u32,
    pub last_gacha_reward: String,
    pub equips: Vec<V3EquipItemWire>,
    pub items: Vec<V3StackItemWire>,
    pub filter_min_tier: u8,
    pub filter_min_affixes: u8,
    pub filter_min_gold_affixes: u8,
    pub tower_ranks: Vec<V3TowerRankRowWire>,
    pub titles: Vec<V3TitleEntryWire>,
    pub title_milestones: Vec<V3TitleMilestoneWire>,
    pub equipped_title_id: String,
    pub equipped_title_name: String,
    pub equipped_title_tier: u8,
    pub title_owned_count: u32,
    pub title_total_bonus_summary: String,
    pub gacha_pull_seq: u64,
    pub gacha_batch_results: Vec<V3GachaOutcomeWire>,
    pub daily_caps: Vec<V3DailyCapWire>,
    pub combat_power: Option<V3CombatPowerWire>,
    pub map_recommendations: Vec<V3MapRecWire>,
    /// Server-driven modal trigger (`0=none`, `1=SecretRealm`, `2=Gacha`).
    pub open_sheet: u8,
    pub filter: V3EquipFilterWire,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn encode_c2s<'a>(
    b: &mut FlatBufferBuilder<'a>,
    action: V3ActionKind,
    param_str: &str,
    param_u64: u64,
    min_tier: u8,
    min_affixes: u8,
    min_gold_affixes: u8,
    filter: V3EquipFilterWire,
) -> (p::AnyC2s, WIPOffset<UnionWIPOffset>) {
    let param_str = b.create_string(param_str);
    let req = p::C2sV3Action::create(
        b,
        &p::C2sV3ActionArgs {
            action: p::V3ActionKind(action as u8),
            param_str: Some(param_str),
            param_u64,
            min_tier,
            min_affixes,
            min_gold_affixes,
            filter_auto_recycle: filter.auto_recycle,
            filter_match_mode: filter.match_mode,
            filter_tier_mask: filter.tier_mask,
            filter_slot_mask: filter.slot_mask,
            filter_min_level: filter.min_level,
            filter_affix_mask: filter.affix_mask,
            filter_affix_match_all: filter.affix_match_all,
            filter_affix_require_gold: filter.affix_require_gold,
            filter_protect_enchanted: filter.protect_enchanted,
            filter_protect_enhanced: filter.protect_enhanced,
        },
    );
    (p::AnyC2s::C2sV3Action, req.as_union_value())
}

pub(crate) fn decode_c2s(wrapper: p::C2sWrapper<'_>) -> Result<C2sMsg> {
    let req = wrapper
        .msg_as_c2s_v3_action()
        .ok_or_else(|| anyhow!("missing C2sV3Action"))?;
    let action = V3ActionKind::from_u8(req.action().0)
        .ok_or_else(|| anyhow!("unknown V3ActionKind {}", req.action().0))?;
    Ok(C2sMsg::V3Action {
        action,
        param_str: req.param_str().unwrap_or_default().to_string(),
        param_u64: req.param_u64(),
        min_tier: req.min_tier(),
        min_affixes: req.min_affixes(),
        min_gold_affixes: req.min_gold_affixes(),
        filter: V3EquipFilterWire {
            auto_recycle: req.filter_auto_recycle(),
            match_mode: req.filter_match_mode(),
            tier_mask: req.filter_tier_mask(),
            slot_mask: req.filter_slot_mask(),
            min_level: req.filter_min_level(),
            affix_mask: req.filter_affix_mask(),
            affix_match_all: req.filter_affix_match_all(),
            affix_require_gold: req.filter_affix_require_gold(),
            protect_enchanted: req.filter_protect_enchanted(),
            protect_enhanced: req.filter_protect_enhanced(),
        },
    })
}

/// Encode a complete size-prefixed `S2cWrapper { S2cV3State }` binary FlatBuffers frame.
pub fn encode_state_frame(state: &V3StateWire) -> Vec<u8> {
    let mut b = FlatBufferBuilder::with_capacity(2048);

    let tide_maps: Vec<_> = state
        .tide_maps
        .iter()
        .map(|t| {
            let map_name = b.create_string(&t.map_name);
            p::V3TideMap::create(
                &mut b,
                &p::V3TideMapArgs {
                    map_name: Some(map_name),
                    x: t.x,
                    y: t.y,
                },
            )
        })
        .collect();
    let tide_maps = b.create_vector(&tide_maps);

    let realm_options: Vec<_> = state
        .realm_options
        .iter()
        .map(|r| {
            let id = b.create_string(&r.id);
            let label = b.create_string(&r.label);
            let map_name = b.create_string(&r.map_name);
            p::V3RealmOption::create(
                &mut b,
                &p::V3RealmOptionArgs {
                    id: Some(id),
                    label: Some(label),
                    map_name: Some(map_name),
                    entry_fee: r.entry_fee,
                },
            )
        })
        .collect();
    let realm_options = b.create_vector(&realm_options);

    let equips: Vec<_> = state
        .equips
        .iter()
        .map(|e| {
            let affixes: Vec<_> = e
                .affixes
                .iter()
                .map(|a| {
                    let stat_id = b.create_string(&a.stat_id);
                    let label = b.create_string(&a.label);
                    p::V3Affix::create(
                        &mut b,
                        &p::V3AffixArgs {
                            stat_id: Some(stat_id),
                            label: Some(label),
                            value: a.value,
                            gold: a.gold,
                        },
                    )
                })
                .collect();
            let affixes = b.create_vector(&affixes);
            let name = b.create_string(&e.name);
            let enchant_label = b.create_string(&e.enchant_label);
            p::V3EquipItem::create(
                &mut b,
                &p::V3EquipItemArgs {
                    item_uid: e.item_uid,
                    name: Some(name),
                    slot_kind: e.slot_kind,
                    tier: e.tier,
                    affixes: Some(affixes),
                    enchant_label: Some(enchant_label),
                    enchant_remaining_secs: e.enchant_remaining_secs,
                    level: e.level,
                    enhance_stars: e.enhance_stars,
                },
            )
        })
        .collect();
    let equips = b.create_vector(&equips);

    let items: Vec<_> = state
        .items
        .iter()
        .map(|it| {
            let name = b.create_string(&it.name);
            p::V3StackItem::create(
                &mut b,
                &p::V3StackItemArgs {
                    item_uid: it.item_uid,
                    name: Some(name),
                    category: it.category,
                    quantity: it.quantity,
                    pet_spring_remaining_secs: it.pet_spring_remaining_secs,
                },
            )
        })
        .collect();
    let items = b.create_vector(&items);

    let tower_ranks: Vec<_> = state
        .tower_ranks
        .iter()
        .map(|r| {
            let player_name = b.create_string(&r.player_name);
            let profession = b.create_string(&r.profession);
            let weekly_reward_preview = b.create_string(&r.weekly_reward_preview);
            p::V3TowerRankRow::create(
                &mut b,
                &p::V3TowerRankRowArgs {
                    rank: r.rank,
                    player_name: Some(player_name),
                    profession: Some(profession),
                    highest_floor: r.highest_floor,
                    clear_time_secs: r.clear_time_secs,
                    weekly_reward_preview: Some(weekly_reward_preview),
                },
            )
        })
        .collect();
    let tower_ranks = b.create_vector(&tower_ranks);

    let titles: Vec<_> = state
        .titles
        .iter()
        .map(|t| {
            let id = b.create_string(&t.id);
            let name = b.create_string(&t.name);
            let description = b.create_string(&t.description);
            let condition_text = b.create_string(&t.condition_text);
            let bonus_summary = b.create_string(&t.bonus_summary);
            p::V3TitleEntry::create(
                &mut b,
                &p::V3TitleEntryArgs {
                    id: Some(id),
                    name: Some(name),
                    category: t.category,
                    tier: t.tier,
                    description: Some(description),
                    condition_text: Some(condition_text),
                    bonus_summary: Some(bonus_summary),
                    owned: t.owned,
                    equipped: t.equipped,
                    timed: t.timed,
                    expires_remaining_secs: t.expires_remaining_secs,
                },
            )
        })
        .collect();
    let titles = b.create_vector(&titles);

    let title_milestones: Vec<_> = state
        .title_milestones
        .iter()
        .map(|m| {
            let label = b.create_string(&m.label);
            let bonus_summary = b.create_string(&m.bonus_summary);
            p::V3TitleMilestone::create(
                &mut b,
                &p::V3TitleMilestoneArgs {
                    required_count: m.required_count,
                    label: Some(label),
                    bonus_summary: Some(bonus_summary),
                    reached: m.reached,
                },
            )
        })
        .collect();
    let title_milestones = b.create_vector(&title_milestones);

    let gacha_batch_results: Vec<_> = state
        .gacha_batch_results
        .iter()
        .map(|o| {
            let item_name = b.create_string(&o.item_name);
            p::V3GachaOutcome::create(
                &mut b,
                &p::V3GachaOutcomeArgs {
                    tier: o.tier,
                    item_name: Some(item_name),
                    count: o.count,
                    triggered_hard_pity: o.triggered_hard_pity,
                    mythic_pity_after: o.mythic_pity_after,
                    rare_pity_after: o.rare_pity_after,
                },
            )
        })
        .collect();
    let gacha_batch_results = b.create_vector(&gacha_batch_results);

    let daily_caps: Vec<_> = state
        .daily_caps
        .iter()
        .map(|c| {
            let key = b.create_string(&c.key);
            let label = b.create_string(&c.label);
            p::V3DailyCap::create(
                &mut b,
                &p::V3DailyCapArgs {
                    key: Some(key),
                    label: Some(label),
                    used: c.used,
                    limit: c.limit,
                },
            )
        })
        .collect();
    let daily_caps = b.create_vector(&daily_caps);

    let combat_power = state.combat_power.as_ref().map(|cp| {
        let realm_label = b.create_string(&cp.realm_label);
        let advice = b.create_string(&cp.advice);
        p::V3CombatPower::create(
            &mut b,
            &p::V3CombatPowerArgs {
                total_cp: cp.total_cp,
                offense_score: cp.offense_score,
                survival_score: cp.survival_score,
                gear_score: cp.gear_score,
                pet_score: cp.pet_score,
                mount_title_score: cp.mount_title_score,
                realm_label: Some(realm_label),
                advice: Some(advice),
            },
        )
    });

    let map_recommendations: Vec<_> = state
        .map_recommendations
        .iter()
        .map(|m| {
            let map_name = b.create_string(&m.map_name);
            let tier_label = b.create_string(&m.tier_label);
            let material_tier_label = b.create_string(&m.material_tier_label);
            p::V3MapRec::create(
                &mut b,
                &p::V3MapRecArgs {
                    map_name: Some(map_name),
                    track_code: m.track_code,
                    difficulty_tier: m.difficulty_tier,
                    tier_label: Some(tier_label),
                    recommended_cp_min: m.recommended_cp_min,
                    recommended_cp_optimal: m.recommended_cp_optimal,
                    status_code: m.status_code,
                    equip_drop_mult_x100: m.equip_drop_mult_x100,
                    gold_affix_mult_x100: m.gold_affix_mult_x100,
                    rare_drop_mult_x100: m.rare_drop_mult_x100,
                    material_tier_label: Some(material_tier_label),
                    land_scroll_selectable: m.land_scroll_selectable,
                    entrance_x: m.entrance_x,
                    entrance_y: m.entrance_y,
                },
            )
        })
        .collect();
    let map_recommendations = b.create_vector(&map_recommendations);

    let message = b.create_string(&state.message);
    let period_label = b.create_string(&state.period_label);
    let last_gacha_reward = b.create_string(&state.last_gacha_reward);
    let equipped_title_id = b.create_string(&state.equipped_title_id);
    let equipped_title_name = b.create_string(&state.equipped_title_name);
    let title_total_bonus_summary = b.create_string(&state.title_total_bonus_summary);

    let body = p::S2cV3State::create(
        &mut b,
        &p::S2cV3StateArgs {
            ok: state.ok,
            message: Some(message),
            period_label: Some(period_label),
            equip_drop_mult: state.equip_drop_mult,
            gold_affix_mult: state.gold_affix_mult,
            rare_drop_mult: state.rare_drop_mult,
            tide_maps: Some(tide_maps),
            next_rotation_secs: state.next_rotation_secs,
            realm_options: Some(realm_options),
            token_count: state.token_count,
            mythic_pity: state.mythic_pity,
            mythic_hard_pity: state.mythic_hard_pity,
            rare_pity: state.rare_pity,
            rare_hard_pity: state.rare_hard_pity,
            last_gacha_reward: Some(last_gacha_reward),
            equips: Some(equips),
            items: Some(items),
            filter_min_tier: state.filter_min_tier,
            filter_min_affixes: state.filter_min_affixes,
            filter_min_gold_affixes: state.filter_min_gold_affixes,
            tower_ranks: Some(tower_ranks),
            titles: Some(titles),
            title_milestones: Some(title_milestones),
            equipped_title_id: Some(equipped_title_id),
            equipped_title_name: Some(equipped_title_name),
            equipped_title_tier: state.equipped_title_tier,
            title_owned_count: state.title_owned_count,
            title_total_bonus_summary: Some(title_total_bonus_summary),
            gacha_pull_seq: state.gacha_pull_seq,
            gacha_batch_results: Some(gacha_batch_results),
            daily_caps: Some(daily_caps),
            combat_power,
            map_recommendations: Some(map_recommendations),
            open_sheet: state.open_sheet,
            filter_auto_recycle: state.filter.auto_recycle,
            filter_match_mode: state.filter.match_mode,
            filter_tier_mask: state.filter.tier_mask,
            filter_slot_mask: state.filter.slot_mask,
            filter_min_level: state.filter.min_level,
            filter_affix_mask: state.filter.affix_mask,
            filter_affix_match_all: state.filter.affix_match_all,
            filter_affix_require_gold: state.filter.affix_require_gold,
            filter_protect_enchanted: state.filter.protect_enchanted,
            filter_protect_enhanced: state.filter.protect_enhanced,
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cV3State,
            msg: Some(body.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}

/// Decode a size-prefixed `S2cWrapper { S2cV3State }` frame.
pub fn decode_state_frame(frame: &[u8]) -> Option<V3StateWire> {
    let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper<'_>>(frame).ok()?;
    let st = wrapper.msg_as_s2c_v3_state()?;
    Some(V3StateWire {
        ok: st.ok(),
        message: st.message().unwrap_or_default().to_string(),
        period_label: st.period_label().unwrap_or_default().to_string(),
        equip_drop_mult: st.equip_drop_mult(),
        gold_affix_mult: st.gold_affix_mult(),
        rare_drop_mult: st.rare_drop_mult(),
        tide_maps: st
            .tide_maps()
            .map(|v| {
                v.iter()
                    .map(|t| V3TideMapWire {
                        map_name: t.map_name().unwrap_or_default().to_string(),
                        x: t.x(),
                        y: t.y(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        next_rotation_secs: st.next_rotation_secs(),
        realm_options: st
            .realm_options()
            .map(|v| {
                v.iter()
                    .map(|r| V3RealmOptionWire {
                        id: r.id().unwrap_or_default().to_string(),
                        label: r.label().unwrap_or_default().to_string(),
                        map_name: r.map_name().unwrap_or_default().to_string(),
                        entry_fee: r.entry_fee(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        token_count: st.token_count(),
        mythic_pity: st.mythic_pity(),
        mythic_hard_pity: st.mythic_hard_pity(),
        rare_pity: st.rare_pity(),
        rare_hard_pity: st.rare_hard_pity(),
        last_gacha_reward: st.last_gacha_reward().unwrap_or_default().to_string(),
        equips: st
            .equips()
            .map(|v| {
                v.iter()
                    .map(|e| V3EquipItemWire {
                        item_uid: e.item_uid(),
                        name: e.name().unwrap_or_default().to_string(),
                        slot_kind: e.slot_kind(),
                        tier: e.tier(),
                        affixes: e
                            .affixes()
                            .map(|av| {
                                av.iter()
                                    .map(|a| V3AffixWire {
                                        stat_id: a.stat_id().unwrap_or_default().to_string(),
                                        label: a.label().unwrap_or_default().to_string(),
                                        value: a.value(),
                                        gold: a.gold(),
                                    })
                                    .collect()
                            })
                            .unwrap_or_default(),
                        enchant_label: e.enchant_label().unwrap_or_default().to_string(),
                        enchant_remaining_secs: e.enchant_remaining_secs(),
                        level: e.level(),
                        enhance_stars: e.enhance_stars(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        items: st
            .items()
            .map(|v| {
                v.iter()
                    .map(|it| V3StackItemWire {
                        item_uid: it.item_uid(),
                        name: it.name().unwrap_or_default().to_string(),
                        category: it.category(),
                        quantity: it.quantity(),
                        pet_spring_remaining_secs: it.pet_spring_remaining_secs(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        filter_min_tier: st.filter_min_tier(),
        filter_min_affixes: st.filter_min_affixes(),
        filter_min_gold_affixes: st.filter_min_gold_affixes(),
        tower_ranks: st
            .tower_ranks()
            .map(|v| {
                v.iter()
                    .map(|r| V3TowerRankRowWire {
                        rank: r.rank(),
                        player_name: r.player_name().unwrap_or_default().to_string(),
                        profession: r.profession().unwrap_or_default().to_string(),
                        highest_floor: r.highest_floor(),
                        clear_time_secs: r.clear_time_secs(),
                        weekly_reward_preview: r
                            .weekly_reward_preview()
                            .unwrap_or_default()
                            .to_string(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        titles: st
            .titles()
            .map(|v| {
                v.iter()
                    .map(|t| V3TitleEntryWire {
                        id: t.id().unwrap_or_default().to_string(),
                        name: t.name().unwrap_or_default().to_string(),
                        category: t.category(),
                        tier: t.tier(),
                        description: t.description().unwrap_or_default().to_string(),
                        condition_text: t.condition_text().unwrap_or_default().to_string(),
                        bonus_summary: t.bonus_summary().unwrap_or_default().to_string(),
                        owned: t.owned(),
                        equipped: t.equipped(),
                        timed: t.timed(),
                        expires_remaining_secs: t.expires_remaining_secs(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        title_milestones: st
            .title_milestones()
            .map(|v| {
                v.iter()
                    .map(|m| V3TitleMilestoneWire {
                        required_count: m.required_count(),
                        label: m.label().unwrap_or_default().to_string(),
                        bonus_summary: m.bonus_summary().unwrap_or_default().to_string(),
                        reached: m.reached(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        equipped_title_id: st.equipped_title_id().unwrap_or_default().to_string(),
        equipped_title_name: st.equipped_title_name().unwrap_or_default().to_string(),
        equipped_title_tier: st.equipped_title_tier(),
        title_owned_count: st.title_owned_count(),
        title_total_bonus_summary: st.title_total_bonus_summary().unwrap_or_default().to_string(),
        gacha_pull_seq: st.gacha_pull_seq(),
        gacha_batch_results: st
            .gacha_batch_results()
            .map(|v| {
                v.iter()
                    .map(|o| V3GachaOutcomeWire {
                        tier: o.tier(),
                        item_name: o.item_name().unwrap_or_default().to_string(),
                        count: o.count(),
                        triggered_hard_pity: o.triggered_hard_pity(),
                        mythic_pity_after: o.mythic_pity_after(),
                        rare_pity_after: o.rare_pity_after(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        daily_caps: st
            .daily_caps()
            .map(|v| {
                v.iter()
                    .map(|c| V3DailyCapWire {
                        key: c.key().unwrap_or_default().to_string(),
                        label: c.label().unwrap_or_default().to_string(),
                        used: c.used(),
                        limit: c.limit(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        combat_power: st.combat_power().map(|cp| V3CombatPowerWire {
            total_cp: cp.total_cp(),
            offense_score: cp.offense_score(),
            survival_score: cp.survival_score(),
            gear_score: cp.gear_score(),
            pet_score: cp.pet_score(),
            mount_title_score: cp.mount_title_score(),
            realm_label: cp.realm_label().unwrap_or_default().to_string(),
            advice: cp.advice().unwrap_or_default().to_string(),
        }),
        map_recommendations: st
            .map_recommendations()
            .map(|v| {
                v.iter()
                    .map(|m| V3MapRecWire {
                        map_name: m.map_name().unwrap_or_default().to_string(),
                        track_code: m.track_code(),
                        difficulty_tier: m.difficulty_tier(),
                        tier_label: m.tier_label().unwrap_or_default().to_string(),
                        recommended_cp_min: m.recommended_cp_min(),
                        recommended_cp_optimal: m.recommended_cp_optimal(),
                        status_code: m.status_code(),
                        equip_drop_mult_x100: m.equip_drop_mult_x100(),
                        gold_affix_mult_x100: m.gold_affix_mult_x100(),
                        rare_drop_mult_x100: m.rare_drop_mult_x100(),
                        material_tier_label: m.material_tier_label().unwrap_or_default().to_string(),
                        land_scroll_selectable: m.land_scroll_selectable(),
                        entrance_x: m.entrance_x(),
                        entrance_y: m.entrance_y(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        open_sheet: st.open_sheet(),
        filter: V3EquipFilterWire {
            auto_recycle: st.filter_auto_recycle(),
            match_mode: st.filter_match_mode(),
            tier_mask: st.filter_tier_mask(),
            slot_mask: st.filter_slot_mask(),
            min_level: st.filter_min_level(),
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
    fn v3_state_and_c2s_action_binary_flatbuffers_roundtrip() {
        let orig = V3StateWire {
            ok: true,
            message: "ok".into(),
            period_label: "双休日狂欢".into(),
            equip_drop_mult: 1.35,
            gold_affix_mult: 1.4,
            rare_drop_mult: 1.5,
            tide_maps: vec![V3TideMapWire {
                map_name: "武当山".into(),
                x: 640,
                y: 480,
            }],
            next_rotation_secs: 4200,
            realm_options: vec![V3RealmOptionWire {
                id: "qixing_2f".into(),
                label: "七星洞二层".into(),
                map_name: "七星洞二层".into(),
                entry_fee: 20_000,
            }],
            token_count: 5,
            mythic_pity: 12,
            mythic_hard_pity: 120,
            rare_pity: 3,
            rare_hard_pity: 25,
            last_gacha_reward: "雪刃虎".into(),
            equips: vec![V3EquipItemWire {
                item_uid: 1001,
                name: "青霜剑".into(),
                slot_kind: 1,
                tier: 4,
                affixes: vec![V3AffixWire {
                    stat_id: "hp_regen".into(),
                    label: "回血 +240".into(),
                    value: 240,
                    gold: true,
                }],
                enchant_label: "24h 烈焰附魔".into(),
                enchant_remaining_secs: 86_000,
                level: 80,
                enhance_stars: 5,
            }],
            items: vec![V3StackItemWire {
                item_uid: 2001,
                name: "神器碎片".into(),
                category: 1,
                quantity: 18,
                pet_spring_remaining_secs: 0,
            }],
            filter_min_tier: 2,
            filter_min_affixes: 3,
            filter_min_gold_affixes: 1,
            tower_ranks: vec![V3TowerRankRowWire {
                rank: 1,
                player_name: "剑尊".into(),
                profession: "道家".into(),
                highest_floor: 30,
                clear_time_secs: 412,
                weekly_reward_preview: "天兽令×3 + 200万钱".into(),
            }],
            titles: vec![V3TitleEntryWire {
                id: "tower_weekly_rank1".into(),
                name: "通天剑圣".into(),
                category: 2,
                tier: 4,
                description: "本周通天塔全服榜首，剑指凌霄。".into(),
                condition_text: "通天塔周结算第 1 名（有效期 7 天）".into(),
                bonus_summary: "攻击+2% · 防御+2% · 气血+2%".into(),
                owned: true,
                equipped: true,
                timed: true,
                expires_remaining_secs: 604_800,
            }],
            title_milestones: vec![V3TitleMilestoneWire {
                required_count: 3,
                label: "初涉图鉴".into(),
                bonus_summary: "气血+200 · 防御+1%".into(),
                reached: false,
            }],
            equipped_title_id: "tower_weekly_rank1".into(),
            equipped_title_name: "通天剑圣".into(),
            equipped_title_tier: 4,
            title_owned_count: 1,
            title_total_bonus_summary: "攻击+2% · 防御+2% · 气血+2%".into(),
            gacha_pull_seq: 7,
            gacha_batch_results: vec![
                V3GachaOutcomeWire {
                    tier: 2,
                    item_name: "齐天大圣".into(),
                    count: 1,
                    triggered_hard_pity: true,
                    mythic_pity_after: 0,
                    rare_pity_after: 0,
                },
                V3GachaOutcomeWire {
                    tier: 0,
                    item_name: "兽魂石".into(),
                    count: 2,
                    triggered_hard_pity: false,
                    mythic_pity_after: 1,
                    rare_pity_after: 1,
                },
            ],
            daily_caps: vec![V3DailyCapWire {
                key: "enhance_gem".into(),
                label: "强化宝石(野外)".into(),
                used: 3,
                limit: 8,
            }],
            combat_power: Some(V3CombatPowerWire {
                total_cp: 31_800,
                offense_score: 24_000,
                survival_score: 19_000,
                gear_score: 7_600,
                pet_score: 4_500,
                mount_title_score: 3_600,
                realm_label: "元婴出窍".into(),
                advice: "可前往中2·华中中阶刷仙器胚子".into(),
            }),
            map_recommendations: vec![V3MapRecWire {
                map_name: "巫山".into(),
                track_code: 2,
                difficulty_tier: 4,
                tier_label: "中2·华中中阶".into(),
                recommended_cp_min: 24_000,
                recommended_cp_optimal: 48_000,
                status_code: 1,
                equip_drop_mult_x100: 118,
                gold_affix_mult_x100: 122,
                rare_drop_mult_x100: 125,
                material_tier_label: "T4 仙材(高)".into(),
                land_scroll_selectable: true,
                entrance_x: 499,
                entrance_y: 4738,
            }],
            open_sheet: 1,
            filter: V3EquipFilterWire {
                auto_recycle: true,
                match_mode: 1,
                tier_mask: 0b0011_1000,
                slot_mask: 0b0000_0011,
                min_level: 60,
                affix_mask: 0b0011_0000,
                affix_match_all: true,
                affix_require_gold: true,
                protect_enchanted: true,
                protect_enhanced: false,
            },
        };
        let bytes = encode_state_frame(&orig);
        let decoded = decode_state_frame(&bytes).expect("valid S2cV3State frame");
        assert_eq!(decoded, orig);
    }
}
