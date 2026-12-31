//! The rows of the filter window.

use super::*;

/// Presets, any-or-all, tiers and slots.
pub(super) fn draw_presets_and_kinds(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    rule: &mut UiEquipFilterRule,
) {
    let (wx, wy, _, _) = WINDOW;
    // Row 1: Quick Presets (y = wy + 46)
    glass::label(
        ui,
        frame,
        (wx + 14.0, wy + 46.0, 38.0, 18.0),
        xlqy_core::tr!("方案"),
        8.8,
        theme::LABEL_2,
    );
    let presets: [(&str, &str, fn() -> UiEquipFilterRule); 4] = [
        ("all", xlqy_core::tr!("全收"), UiEquipFilterRule::preset_keep_all),
        (
            "gold",
            xlqy_core::tr!("留极品词条"),
            UiEquipFilterRule::preset_keep_gold_affix,
        ),
        (
            "immortal",
            xlqy_core::tr!("留仙神"),
            UiEquipFilterRule::preset_keep_immortal_plus,
        ),
        (
            "divine",
            xlqy_core::tr!("只留神器"),
            UiEquipFilterRule::preset_divine_only,
        ),
    ];
    let mut px = wx + 54.0;
    for (key, lbl, builder) in presets {
        let w = if key == "gold" { 78.0 } else { 64.0 };
        if glass_pill_button(
            ui,
            frame,
            PARENT,
            &format!("v3.filter.preset.{key}"),
            (px, wy + 46.0, w, 18.0),
            lbl,
            false,
            true,
        ) {
            *rule = builder();
        }
        px += w + 6.0;
    }

    // Row 2: Match logic OR vs AND (y = wy + 70)
    glass::label(
        ui,
        frame,
        (wx + 14.0, wy + 70.0, 38.0, 18.0),
        xlqy_core::tr!("逻辑"),
        8.8,
        theme::LABEL_2,
    );
    if toggle_chip(
        ui,
        frame,
        "v3.filter.logic.or",
        (wx + 54.0, wy + 70.0, 140.0, 18.0),
        xlqy_core::tr!("满足任一条件保留"),
        rule.match_mode == 0,
        GOLD_BRIGHT,
    ) {
        rule.match_mode = 0;
    }
    if toggle_chip(
        ui,
        frame,
        "v3.filter.logic.and",
        (wx + 200.0, wy + 70.0, 144.0, 18.0),
        xlqy_core::tr!("全部满足才保留"),
        rule.match_mode == 1,
        GOLD_BRIGHT,
    ) {
        rule.match_mode = 1;
    }

    // Row 3: 5 Independent Tier Checkboxes (y = wy + 96)
    glass::label(
        ui,
        frame,
        (wx + 14.0, wy + 96.0, 48.0, 18.0),
        xlqy_core::tr!("品阶"),
        8.8,
        theme::LABEL_2,
    );
    for t in 0u8..5 {
        let (t_lbl, t_col, _) = tier_style(t);
        let checked = rule.has_tier(t);
        if toggle_chip(
            ui,
            frame,
            &format!("v3.filter.tier.{t}"),
            (wx + 54.0 + f32::from(t) * 58.0, wy + 96.0, 54.0, 19.0),
            t_lbl,
            checked,
            t_col,
        ) {
            rule.toggle_tier(t);
        }
    }

    // Row 4-5: 7 Slot Checkboxes + 全选 (y = wy + 124, wy + 147)
    glass::label(
        ui,
        frame,
        (wx + 14.0, wy + 124.0, 48.0, 18.0),
        xlqy_core::tr!("部位"),
        8.8,
        theme::LABEL_2,
    );
    if toggle_chip(
        ui,
        frame,
        "v3.filter.slot.all",
        (wx + 54.0, wy + 124.0, 54.0, 19.0),
        xlqy_core::tr!("全选"),
        rule.has_all_slots(),
        GOLD_BRIGHT,
    ) {
        rule.slot_mask = 0;
    }
    for (idx, lbl) in canonical_slot_labels().iter().enumerate() {
        let (sx, sy) = if idx < 4 {
            (wx + 114.0 + idx as f32 * 58.0, wy + 124.0)
        } else {
            (wx + 54.0 + (idx - 4) as f32 * 58.0, wy + 147.0)
        };
        let checked = rule.has_slot(idx as u8);
        if toggle_chip(
            ui,
            frame,
            &format!("v3.filter.slot.{idx}"),
            (sx, sy, 54.0, 19.0),
            lbl,
            checked,
            theme::IOS_TEAL,
        ) {
            rule.toggle_slot(idx as u8);
        }
    }
}

/// Lowest level and how many affixes.
pub(super) fn draw_thresholds(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    rule: &mut UiEquipFilterRule,
) {
    let (wx, wy, _, _) = WINDOW;
    // Row 6-7: Numeric Thresholds (Level / Min Affixes / Min Gold Affixes)
    glass::label(
        ui,
        frame,
        (wx + 14.0, wy + 176.0, 54.0, 18.0),
        xlqy_core::tr!("最低等级"),
        8.8,
        theme::LABEL_2,
    );
    let lv_lbl = if rule.min_level == 0 {
        xlqy_core::tr!("不限").to_string()
    } else {
        format!("Lv.{}", rule.min_level)
    };
    let lv_delta = stepper(
        ui,
        frame,
        "v3.filter.min_level",
        wx + 74.0,
        wy + 176.0,
        46.0,
        &lv_lbl,
        rule.min_level > 0,
        rule.min_level < 120,
    );
    if lv_delta < 0 {
        rule.min_level = rule.min_level.saturating_sub(10);
    } else if lv_delta > 0 {
        rule.min_level = (rule.min_level + 10).min(120);
    }

    glass::label(
        ui,
        frame,
        (wx + 14.0, wy + 201.0, 54.0, 18.0),
        xlqy_core::tr!("词条数 ≥"),
        8.8,
        theme::LABEL_2,
    );
    let aff_lbl = if rule.min_affixes == 0 {
        xlqy_core::tr!("不限").to_string()
    } else {
        format!("{}", rule.min_affixes)
    };
    let aff_delta = stepper(
        ui,
        frame,
        "v3.filter.min_affix",
        wx + 74.0,
        wy + 201.0,
        34.0,
        &aff_lbl,
        rule.min_affixes > 0,
        rule.min_affixes < 4,
    );
    if aff_delta < 0 {
        rule.min_affixes = rule.min_affixes.saturating_sub(1);
    } else if aff_delta > 0 {
        rule.min_affixes = (rule.min_affixes + 1).min(4);
    }

    glass::label(
        ui,
        frame,
        (wx + 184.0, wy + 201.0, 56.0, 18.0),
        xlqy_core::tr!("金词条 ≥"),
        8.8,
        theme::LABEL_2,
    );
    let gld_lbl = if rule.min_gold_affixes == 0 {
        xlqy_core::tr!("不限").to_string()
    } else {
        format!("{}", rule.min_gold_affixes)
    };
    let gld_delta = stepper(
        ui,
        frame,
        "v3.filter.min_gold",
        wx + 244.0,
        wy + 201.0,
        34.0,
        &gld_lbl,
        rule.min_gold_affixes > 0,
        rule.min_gold_affixes < 4,
    );
    if gld_delta < 0 {
        rule.min_gold_affixes = rule.min_gold_affixes.saturating_sub(1);
    } else if gld_delta > 0 {
        rule.min_gold_affixes = (rule.min_gold_affixes + 1).min(4);
    }
}

/// The wanted affixes and what is always kept.
pub(super) fn draw_affixes_and_locks(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    rule: &mut UiEquipFilterRule,
) {
    let (wx, wy, _, _) = WINDOW;
    // Row 8-10: 8 Specific Affix Checkboxes + Modifiers (y = wy + 230..295)
    glass::label(
        ui,
        frame,
        (wx + 14.0, wy + 230.0, 48.0, 18.0),
        xlqy_core::tr!("词条"),
        8.8,
        theme::LABEL_2,
    );
    for (idx, (_id, lbl)) in canonical_affix_specs().iter().enumerate() {
        let col = (idx % 4) as f32;
        let row = (idx / 4) as f32;
        let bit = 1u32 << idx;
        let checked = (rule.affix_mask & bit) != 0;
        if toggle_chip(
            ui,
            frame,
            &format!("v3.filter.affix.{idx}"),
            (wx + 54.0 + col * 73.0, wy + 230.0 + row * 23.0, 69.0, 19.0),
            lbl,
            checked,
            theme::IOS_ORANGE,
        ) {
            rule.affix_mask ^= bit;
        }
    }
    if toggle_chip(
        ui,
        frame,
        "v3.filter.affix_match_all",
        (wx + 54.0, wy + 278.0, 148.0, 18.0),
        if rule.affix_match_all {
            xlqy_core::tr!("✓ 须同时含全部勾选词条")
        } else {
            xlqy_core::tr!("○ 须同时含全部勾选词条")
        },
        rule.affix_match_all,
        GOLD_BRIGHT,
    ) {
        rule.affix_match_all = !rule.affix_match_all;
    }
    if toggle_chip(
        ui,
        frame,
        "v3.filter.affix_require_gold",
        (wx + 208.0, wy + 278.0, 136.0, 18.0),
        if rule.affix_require_gold {
            xlqy_core::tr!("✓ 仅金色词条生效")
        } else {
            xlqy_core::tr!("○ 仅金色词条生效")
        },
        rule.affix_require_gold,
        theme::IOS_ORANGE,
    ) {
        rule.affix_require_gold = !rule.affix_require_gold;
    }

    // Row 11: Safety Protection Locks (y = wy + 308)
    glass::label(
        ui,
        frame,
        (wx + 14.0, wy + 308.0, 48.0, 18.0),
        xlqy_core::tr!("保护"),
        8.8,
        theme::LABEL_2,
    );
    if toggle_chip(
        ui,
        frame,
        "v3.filter.protect_enchanted",
        (wx + 54.0, wy + 308.0, 140.0, 19.0),
        if rule.protect_enchanted {
            xlqy_core::tr!("✓ 保留已附魔装备")
        } else {
            xlqy_core::tr!("○ 保留已附魔装备")
        },
        rule.protect_enchanted,
        theme::IOS_GREEN,
    ) {
        rule.protect_enchanted = !rule.protect_enchanted;
    }
    if toggle_chip(
        ui,
        frame,
        "v3.filter.protect_enhanced",
        (wx + 200.0, wy + 308.0, 144.0, 19.0),
        if rule.protect_enhanced {
            xlqy_core::tr!("✓ 保留已强化装备")
        } else {
            xlqy_core::tr!("○ 保留已强化装备")
        },
        rule.protect_enhanced,
        theme::IOS_GREEN,
    ) {
        rule.protect_enhanced = !rule.protect_enhanced;
    }
}
