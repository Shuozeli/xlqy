//! 滤装规则: composable keep-or-recycle rule over the unified 1,000-slot `world.bag`.

use xlqy_core::tr;
use xlqy_core::v3_ui::{
    canonical_affix_specs, canonical_slot_labels, preview_bag_filter_counts, UiEquipFilterRule,
    V3LiveState,
};

use super::page::{key, Key, Page};
use super::Seen;

const HIGHEST_LEVEL: u16 = 120;
const MOST_AFFIXES: u8 = 4;

#[derive(Default)]
pub(super) struct Filter {
    pub rule: UiEquipFilterRule,
    rule_known: bool,
}

fn tier_label(tier: u8) -> &'static str {
    match tier {
        0 => tr!("凡器"),
        1 => tr!("法器"),
        2 => tr!("宝器"),
        3 => tr!("仙器"),
        _ => tr!("神器"),
    }
}

impl Filter {
    pub(super) fn receive(&mut self, live: &V3LiveState) {
        // Once: afterwards the player may be editing.
        if !std::mem::replace(&mut self.rule_known, true) {
            self.rule = live.filter_rule.clone();
        }
    }

    pub(super) fn edit_rule(&mut self, field: &str, a: i32) {
        let rule = &mut self.rule;
        let place = u8::try_from(a).unwrap_or(0);
        let step = |value: u8| value.saturating_add_signed(a.signum() as i8).min(MOST_AFFIXES);
        match field {
            "keep_all" => *rule = UiEquipFilterRule::preset_keep_all(),
            "keep_gold" => *rule = UiEquipFilterRule::preset_keep_gold_affix(),
            "keep_immortal" => *rule = UiEquipFilterRule::preset_keep_immortal_plus(),
            "keep_divine" => *rule = UiEquipFilterRule::preset_divine_only(),
            "auto" => rule.auto_recycle = !rule.auto_recycle,
            "match" => rule.match_mode = place.min(1),
            "tier" if place < 5 => rule.toggle_tier(place),
            "slot" if place < 7 => rule.toggle_slot(place),
            "all_slots" => rule.slot_mask = 0,
            "level" => {
                let level = rule.min_level.saturating_add_signed(a.signum() as i16 * 10);
                rule.min_level = level.min(HIGHEST_LEVEL);
            }
            "affixes" => rule.min_affixes = step(rule.min_affixes),
            "gold_affixes" => rule.min_gold_affixes = step(rule.min_gold_affixes),
            "affix" if place < 8 => rule.affix_mask ^= 1 << place,
            "affix_all" => rule.affix_match_all = !rule.affix_match_all,
            "affix_gold" => rule.affix_require_gold = !rule.affix_require_gold,
            "enchanted" => rule.protect_enchanted = !rule.protect_enchanted,
            "enhanced" => rule.protect_enhanced = !rule.protect_enhanced,
            _ => {}
        }
    }

    pub(super) fn page(&self, seen: Seen) -> Page {
        let mut page = Page {
            title: tr!("滤装规则").into(),
            ..Page::default()
        };
        let rule = &self.rule;
        let edit = |label: &str, field: &'static str, a: i32| {
            key(label, "filter_edit", field).number(a)
        };
        let (kept, recycled) =
            preview_bag_filter_counts(&seen.world.bag, &seen.world.item_defs, rule);
        page.line(tr!("当前背包：保留 {} 件 · 回收 {} 件", kept, recycled), "gold");
        let mut row = |label: &str, keys: Vec<Key>| page.choices.push((label.into(), keys));
        row(
            tr!("常用"),
            vec![
                edit(tr!("全收"), "keep_all", 0),
                edit(tr!("留极品词条"), "keep_gold", 0),
                edit(tr!("留仙神"), "keep_immortal", 0),
                edit(tr!("只留神器"), "keep_divine", 0),
                edit(tr!("自动回收掉落"), "auto", 0).chosen(rule.auto_recycle),
            ],
        );
        row(
            tr!("逻辑"),
            vec![
                edit(tr!("满足任一条件保留"), "match", 0).chosen(rule.match_mode == 0),
                edit(tr!("全部满足才保留"), "match", 1).chosen(rule.match_mode == 1),
            ],
        );
        let tiers =
            (0u8..5).map(|t| edit(tier_label(t), "tier", t.into()).chosen(rule.has_tier(t)));
        row(tr!("品阶"), tiers.collect());
        let mut slots = vec![edit(tr!("全选"), "all_slots", 0).chosen(rule.has_all_slots())];
        slots.extend(
            canonical_slot_labels()
                .into_iter()
                .zip(0u8..)
                .map(|(label, slot)| edit(label, "slot", slot.into()).chosen(rule.has_slot(slot))),
        );
        row(tr!("部位"), slots);
        let any = |value: u16| {
            if value == 0 {
                tr!("不限").to_owned()
            } else {
                value.to_string()
            }
        };
        let mut least = |label: String, field: &'static str| {
            row(&label, vec![edit("−", field, -1), edit("+", field, 1)]);
        };
        least(tr!("最低等级 {}", any(rule.min_level)), "level");
        least(tr!("词条数 ≥ {}", any(rule.min_affixes.into())), "affixes");
        least(
            tr!("金词条 ≥ {}", any(rule.min_gold_affixes.into())),
            "gold_affixes",
        );
        let affixes = canonical_affix_specs()
            .into_iter()
            .zip(0i32..)
            .map(|((_, label), place)| {
                edit(label, "affix", place).chosen(rule.affix_mask & (1 << place) != 0)
            });
        row(tr!("词条"), affixes.collect());
        row(
            tr!("词条要求"),
            vec![
                edit(tr!("词条须全部都有"), "affix_all", 0).chosen(rule.affix_match_all),
                edit(tr!("只算金词条"), "affix_gold", 0).chosen(rule.affix_require_gold),
            ],
        );
        row(
            tr!("总是保留"),
            vec![
                edit(tr!("已附魔"), "enchanted", 0).chosen(rule.protect_enchanted),
                edit(tr!("已强化"), "enhanced", 0).chosen(rule.protect_enhanced),
            ],
        );
        page.foot = vec![
            key(tr!("返回背包"), "v3_refresh", "").then("bag"),
            key(tr!("保存"), "filter_save", "").gold().then("bag"),
            key(tr!("保存并回收({})", recycled), "filter_save_recycle", "")
                .style("danger")
                .then("bag"),
        ];
        page
    }
}
