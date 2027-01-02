//! Projection of XLQY 3.0 live state (`V3View`) without retired dual-bag lists.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::wasm_bindgen;
use xlqy_core::v3_ui::{self, V3LiveState};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct V3RecipeView {
    pub id: String,
    pub label: String,
    pub detail: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct V3EnchantView {
    pub id: String,
    pub title: String,
    pub materials: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct V3TimedTierView {
    pub minutes: u32,
    pub fee_text: String,
    pub label: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct V3RealmView {
    pub id: String,
    pub label: String,
    pub map_name: String,
    pub fee_text: String,
    pub affordable: bool,
    pub timed_tiers: Vec<V3TimedTierView>,
    pub active_remaining_secs: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct V3TitleView {
    pub id: String,
    pub name: String,
    pub category: u8,
    pub tier: u8,
    pub condition: String,
    pub bonus: String,
    pub owned: bool,
    pub equipped: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct V3MapRecView {
    pub map_name: String,
    pub track_code: u8,
    pub tier_label: String,
    pub status_code: u8,
    pub cp_min: f64,
    pub scroll_ok: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct V3TowerRowView {
    pub rank: u32,
    pub player: String,
    pub profession: String,
    pub floor: u32,
    pub time_secs: u32,
    pub reward: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct V3View {
    pub loaded: bool,
    pub message: String,
    pub open_sheet: u8,
    pub sky_period: String,
    pub sky_summary: String,
    pub sky_tides: Vec<String>,
    pub cp_total: f64,
    pub cp_realm: String,
    pub cp_advice: String,
    pub cp_breakdown: String,
    pub realms: Vec<V3RealmView>,
    pub gacha_tokens: f64,
    pub gacha_mythic_pity: String,
    pub gacha_rare_pity: String,
    pub gacha_last_reward: String,
    pub gacha_last_batch: Vec<String>,
    pub tower_ranks: Vec<V3TowerRowView>,
    pub titles: Vec<V3TitleView>,
    pub equipped_title_id: String,
    pub equipped_title_name: String,
    pub title_bonus: String,
    pub title_owned: u32,
    pub daily_caps: Vec<String>,
    pub map_recs: Vec<V3MapRecView>,
    pub filter_recipes: Vec<V3RecipeView>,
    pub alchemy_recipes: Vec<V3RecipeView>,
    pub enchants: Vec<V3EnchantView>,
    pub active_timed_realm_map: String,
    pub active_timed_realm_remaining_secs: u32,
}

pub(super) fn project_v3(state: Option<&V3LiveState>) -> V3View {
    let filter_recipes = v3_ui::filter_recipes()
        .map(|r| V3RecipeView {
            id: r.id.to_owned(),
            label: r.label.to_owned(),
            detail: xlqy_core::tr!(
                "{}×{} + {}钱 → {}×{}",
                r.input_item,
                r.input_count,
                r.money_fee,
                r.output_item,
                r.output_count
            ),
        })
        .collect();
    let alchemy_recipes = v3_ui::alchemy_recipes()
        .map(|r| V3RecipeView {
            id: r.id.to_owned(),
            label: format!("{}×{}", r.output_item, r.output_count),
            detail: xlqy_core::tr!("{} · {}钱", r.effect, r.money_fee),
        })
        .collect();
    let enchants = v3_ui::enchants()
        .into_iter()
        .map(|e| V3EnchantView {
            id: e.id.to_owned(),
            title: e.title.to_owned(),
            materials: format!("{}+{}", e.materials[0], e.materials[1]),
        })
        .collect();

    let Some(s) = state else {
        return V3View {
            filter_recipes,
            alchemy_recipes,
            enchants,
            ..V3View::default()
        };
    };

    let (sky_period, sky_summary, sky_tides) = match s.sky_board.as_ref() {
        Some(sb) => (
            sb.period_label.clone(),
            xlqy_core::tr!(
                "掉落×{:.2} · 金词条×{:.2} · 稀有×{:.2} · 下次切换{}s",
                sb.equip_drop_mult,
                sb.gold_affix_mult,
                sb.rare_drop_mult,
                sb.next_rotation_secs
            ),
            sb.tide_maps
                .iter()
                .map(|(m, xy)| format!("{m} ({},{})", xy[0], xy[1]))
                .collect(),
        ),
        None => (String::new(), String::new(), Vec::new()),
    };

    let (cp_total, cp_realm, cp_advice, cp_breakdown) = match s.combat_power.as_ref() {
        Some(cp) => (
            cp.total_cp as f64,
            cp.realm_label.clone(),
            cp.advice.clone(),
            xlqy_core::tr!(
                "攻{} / 生{} / 装{} / 宠{} / 骑称{}",
                cp.offense_score,
                cp.survival_score,
                cp.gear_score,
                cp.pet_score,
                cp.mount_title_score
            ),
        ),
        None => (0.0, String::new(), String::new(), String::new()),
    };

    let (gacha_tokens, gacha_mythic_pity, gacha_rare_pity, gacha_last_reward, gacha_last_batch) =
        match s.gacha.as_ref() {
            Some(g) => (
                g.token_count as f64,
                format!("{}/{}", g.mythic_pity, g.mythic_hard_pity),
                format!("{}/{}", g.rare_pity, g.rare_hard_pity),
                g.last_reward.clone().unwrap_or_default(),
                g.last_batch
                    .iter()
                    .map(|o| {
                        let tier = match o.tier {
                            2 => xlqy_core::tr!("神"),
                            1 => xlqy_core::tr!("稀"),
                            _ => xlqy_core::tr!("普"),
                        };
                        let pity = if o.triggered_hard_pity {
                            xlqy_core::tr!("·保底")
                        } else {
                            ""
                        };
                        format!("[{tier}] {}×{}{pity}", o.item_name, o.count)
                    })
                    .collect(),
            ),
            None => (0.0, String::new(), String::new(), String::new(), Vec::new()),
        };

    V3View {
        loaded: true,
        message: s.message.clone(),
        open_sheet: s.open_sheet,
        sky_period,
        sky_summary,
        sky_tides,
        cp_total,
        cp_realm,
        cp_advice,
        cp_breakdown,
        realms: s
            .realm_options
            .iter()
            .map(|r| V3RealmView {
                id: r.id.clone(),
                label: r.label.clone(),
                map_name: r.map_name.clone(),
                fee_text: r.entry_fee_zh.clone(),
                affordable: r.affordable,
                timed_tiers: r
                    .timed_tiers
                    .iter()
                    .map(|t| V3TimedTierView {
                        minutes: t.minutes,
                        fee_text: t.fee_zh.clone(),
                        label: t.label.clone(),
                    })
                    .collect(),
                active_remaining_secs: r.active_remaining_secs.min(u64::from(u32::MAX)) as u32,
            })
            .collect(),
        gacha_tokens,
        gacha_mythic_pity,
        gacha_rare_pity,
        gacha_last_reward,
        gacha_last_batch,
        tower_ranks: s
            .tower_ranks
            .iter()
            .map(|r| V3TowerRowView {
                rank: r.rank,
                player: r.player_name.clone(),
                profession: r.profession.clone(),
                floor: r.highest_floor,
                time_secs: r.clear_time_secs as u32,
                reward: r.weekly_reward_preview.clone(),
            })
            .collect(),
        titles: s
            .titles
            .iter()
            .map(|t| V3TitleView {
                id: t.id.clone(),
                name: t.name.clone(),
                category: t.category,
                tier: t.tier,
                condition: t.condition_text.clone(),
                bonus: t.bonus_summary.clone(),
                owned: t.owned,
                equipped: t.equipped,
            })
            .collect(),
        equipped_title_id: s.equipped_title_id.clone(),
        equipped_title_name: s.equipped_title_name.clone(),
        title_bonus: s.title_total_bonus_summary.clone(),
        title_owned: s.title_owned_count,
        daily_caps: s
            .daily_caps
            .iter()
            .map(|c| format!("{} {}/{}", c.label, c.used, c.limit))
            .collect(),
        map_recs: s
            .map_recommendations
            .iter()
            .map(|m| V3MapRecView {
                map_name: m.map_name.clone(),
                track_code: m.track_code,
                tier_label: m.tier_label.clone(),
                status_code: m.status_code,
                cp_min: m.recommended_cp_min as f64,
                scroll_ok: m.land_scroll_selectable,
            })
            .collect(),
        filter_recipes,
        alchemy_recipes,
        enchants,
        active_timed_realm_map: s.active_timed_realm_map.clone(),
        active_timed_realm_remaining_secs: s
            .active_timed_realm_remaining_secs
            .min(u64::from(u32::MAX)) as u32,
    }
}
