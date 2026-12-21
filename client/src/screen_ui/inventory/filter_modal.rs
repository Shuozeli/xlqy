//! Composable Multi-Dimensional Equipment Filter Modal (`360×410`, docked left
//! of the classic-scale bag at `x=118, y=38` with zero overlap).
//!
//! Covers:
//! - Auto-recycle toggle on field drops
//! - 4 one-click presets (`全收` / `留极品词条` / `留仙神` / `只留神器`)
//! - Composable `满足任一保留` (OR) vs `全部满足才保留` (AND) logic
//! - 5 independent tier checkboxes (`凡器 / 法器 / 宝器 / 仙器 / 神器`)
//! - 7 equipment slot checkboxes + `全选`
//! - Minimum level, minimum affix count, minimum gold affix count steppers
//! - 8 real affix checkboxes + `须同时含全部勾选词条` + `仅金色词条生效`
//! - Safety protection locks (`保留已附魔装备` / `保留已强化装备`)
//! - Live preview (`当前背包：保留 X 件 · 回收 Y 件`) + `[保存]` + `[保存并回收(Y)]`.

use bevy_egui::egui::{self, Align2, Color32, CornerRadius, Pos2, Stroke, StrokeKind};
use xlqy_core::v3_ui::{
    canonical_affix_specs, canonical_slot_labels, preview_filter_counts, UiEquipEntry,
    UiEquipFilterRule, V3ActionRequest, ALL_SLOTS_MASK, TIER_MASK_EXPLICIT,
};
use xlqy_core::UiEvent;
use xlqy_testkit::{UiNodeKind, UiRenderTree};

use crate::screen_ui::activity_hub::theme;
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, SourceRect};
use crate::screen_ui::root::SourcePlane;
use crate::screen_ui::v3_panels::{glass_pill_button, modal_close_button, tier_style, V3HudState};

pub const WINDOW: SourceRect = (118.0, 38.0, 360.0, 410.0);
const PARENT: &str = "window.V3EquipFilter";

const CHIP_BG: Color32 = Color32::from_rgba_premultiplied(24, 34, 42, 224);
const CHIP_ON_BG: Color32 = Color32::from_rgba_premultiplied(44, 72, 68, 240);
const CHIP_EDGE: Color32 = Color32::from_rgb(108, 94, 62);
const GOLD_BRIGHT: Color32 = Color32::from_rgb(236, 200, 120);

#[allow(clippy::too_many_arguments)]
fn toggle_chip(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    src: SourceRect,
    label: &str,
    checked: bool,
    accent: Color32,
) -> bool {
    let s = frame.plane.scale;
    let rect = frame.rect(src.0, src.1, src.2, src.3);
    let resp = frame.interact(ui, id, rect);
    let hovered = resp.hovered();
    let (bg, edge, fg) = if checked {
        (CHIP_ON_BG, accent, accent)
    } else if hovered {
        (Color32::from_rgba_premultiplied(36, 52, 60, 236), GOLD_BRIGHT, theme::LABEL)
    } else {
        (CHIP_BG, CHIP_EDGE, theme::LABEL_2)
    };
    let r = (4.0 * s).min(rect.height() * 0.35);
    ui.painter().rect_filled(rect, CornerRadius::same(r as u8), bg);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(r as u8),
        Stroke::new(if checked || hovered { 1.1 } else { 0.8 }, edge),
        StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        glass::font(frame, 8.6),
        fg,
    );
    frame.record(
        id,
        PARENT,
        UiNodeKind::Button,
        src,
        vec![glass::text_trace(label, id, 8.6, fg)],
        Some("filter_toggle"),
    );
    resp.clicked()
}

#[allow(clippy::too_many_arguments)]
fn stepper(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id_prefix: &str,
    x: f32,
    y: f32,
    value_w: f32,
    value_label: &str,
    can_dec: bool,
    can_inc: bool,
) -> i8 {
    let mut delta = 0i8;
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        &format!("{id_prefix}.dec"),
        (x, y, 18.0, 18.0),
        "-",
        false,
        can_dec,
    ) {
        delta = -1;
    }
    glass::text(
        ui,
        frame,
        (x + 20.0, y, value_w, 18.0),
        (value_label, 8.8, GOLD_BRIGHT),
        Align2::CENTER_CENTER,
    );
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        &format!("{id_prefix}.inc"),
        (x + 22.0 + value_w, y, 18.0, 18.0),
        "+",
        false,
        can_inc,
    ) {
        delta = 1;
    }
    delta
}

pub fn draw(
    ctx: &egui::Context,
    plane: SourcePlane,
    equips: &[UiEquipEntry],
    state: &mut V3HudState,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<UiEvent>,
    trace: &mut UiRenderTree,
) {
    let win_src = WINDOW;
    let wp = plane.place_window(win_src);
    let rect = wp.rect(win_src.0, win_src.1, win_src.2, win_src.3);

    egui::Area::new(egui::Id::new("xlqy.v3.sheet.equip_filter"))
        .order(egui::Order::Foreground)
        .fixed_pos(rect.min)
        .show(ctx, |ui| {
            ui.set_min_size(rect.size());
            let mut frame = ScreenFrame::new(wp, interactive_rects, events, trace);
            let _ = frame.interact(ui, PARENT, rect);
            frame.record(
                PARENT,
                "ui.screen-tree",
                UiNodeKind::Window,
                win_src,
                Vec::new(),
                Some("equip_filter_modal"),
            );
            glass::paint_sheet(ui, &frame, win_src);

            let (wx, wy, ww, wh) = win_src;
            let rule = &mut state.filter_rule_draft;

            // Header: title + auto-recycle toggle + close button
            glass::text(
                ui,
                &frame,
                (wx + 14.0, wy + 10.0, 110.0, 20.0),
                (xlqy_core::tr!("滤装规则"), 13.0, theme::LABEL),
                Align2::LEFT_CENTER,
            );
            let auto_lbl = if rule.auto_recycle {
                xlqy_core::tr!("✓ 自动回收掉落")
            } else {
                xlqy_core::tr!("○ 自动回收掉落")
            };
            if toggle_chip(
                ui,
                &mut frame,
                "v3.filter.auto_recycle",
                (wx + 178.0, wy + 11.0, 134.0, 20.0),
                auto_lbl,
                rule.auto_recycle,
                theme::IOS_GREEN,
            ) {
                rule.auto_recycle = !rule.auto_recycle;
            }
            modal_close_button(
                ui,
                &mut frame,
                PARENT,
                "v3.filter.close",
                win_src,
                &mut state.equip_filter_open,
            );
            let sep_y = frame.rect(wx, wy + 38.0, ww, 1.0).top();
            ui.painter().line_segment(
                [
                    Pos2::new(frame.rect(wx + 12.0, wy + 38.0, 1.0, 1.0).left(), sep_y),
                    Pos2::new(
                        frame.rect(wx + ww - 12.0, wy + 38.0, 1.0, 1.0).left(),
                        sep_y,
                    ),
                ],
                Stroke::new(1.0, theme::SEPARATOR),
            );

            // Row 1: Quick Presets (y = wy + 46)
            glass::label(
                ui,
                &frame,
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
                    &mut frame,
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
                &frame,
                (wx + 14.0, wy + 70.0, 38.0, 18.0),
                xlqy_core::tr!("逻辑"),
                8.8,
                theme::LABEL_2,
            );
            if toggle_chip(
                ui,
                &mut frame,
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
                &mut frame,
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
                &frame,
                (wx + 14.0, wy + 96.0, 48.0, 18.0),
                xlqy_core::tr!("品阶"),
                8.8,
                theme::LABEL_2,
            );
            let mut tier_bits = rule.effective_tier_mask();
            for t in 0u8..5 {
                let (t_lbl, t_col, _) = tier_style(t);
                let checked = (tier_bits & (1u8 << t)) != 0;
                if toggle_chip(
                    ui,
                    &mut frame,
                    &format!("v3.filter.tier.{t}"),
                    (wx + 54.0 + f32::from(t) * 58.0, wy + 96.0, 54.0, 19.0),
                    t_lbl,
                    checked,
                    t_col,
                ) {
                    tier_bits ^= 1u8 << t;
                    rule.tier_mask = TIER_MASK_EXPLICIT | tier_bits;
                }
            }

            // Row 4-5: 7 Slot Checkboxes + 全选 (y = wy + 124, wy + 147)
            glass::label(
                ui,
                &frame,
                (wx + 14.0, wy + 124.0, 48.0, 18.0),
                xlqy_core::tr!("部位"),
                8.8,
                theme::LABEL_2,
            );
            let all_slots = rule.slot_mask == 0 || (rule.slot_mask & ALL_SLOTS_MASK) == ALL_SLOTS_MASK;
            if toggle_chip(
                ui,
                &mut frame,
                "v3.filter.slot.all",
                (wx + 54.0, wy + 124.0, 54.0, 19.0),
                xlqy_core::tr!("全选"),
                all_slots,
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
                let bit = 1u16 << idx;
                let checked = all_slots || (rule.slot_mask & bit) != 0;
                if toggle_chip(
                    ui,
                    &mut frame,
                    &format!("v3.filter.slot.{idx}"),
                    (sx, sy, 54.0, 19.0),
                    lbl,
                    checked,
                    theme::IOS_TEAL,
                ) {
                    if rule.slot_mask == 0 {
                        // Clicking one slot while all-selected isolates that slot!
                        rule.slot_mask = bit;
                    } else {
                        rule.slot_mask ^= bit;
                        if (rule.slot_mask & ALL_SLOTS_MASK) == ALL_SLOTS_MASK {
                            rule.slot_mask = 0;
                        }
                    }
                }
            }

            // Row 6-7: Numeric Thresholds (Level / Min Affixes / Min Gold Affixes)
            glass::label(
                ui,
                &frame,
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
                &mut frame,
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
                &frame,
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
                &mut frame,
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
                &frame,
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
                &mut frame,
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

            // Row 8-10: 8 Specific Affix Checkboxes + Modifiers (y = wy + 230..295)
            glass::label(
                ui,
                &frame,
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
                    &mut frame,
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
                &mut frame,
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
                &mut frame,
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
                &frame,
                (wx + 14.0, wy + 308.0, 48.0, 18.0),
                xlqy_core::tr!("保护"),
                8.8,
                theme::LABEL_2,
            );
            if toggle_chip(
                ui,
                &mut frame,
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
                &mut frame,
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

            // Footer separator + Live bag preview + [保存] & [保存并回收(Y)]
            let fy = wy + wh - 56.0;
            let fsep = frame.rect(wx, fy, ww, 1.0).top();
            ui.painter().line_segment(
                [
                    Pos2::new(frame.rect(wx + 12.0, fy, 1.0, 1.0).left(), fsep),
                    Pos2::new(frame.rect(wx + ww - 12.0, fy, 1.0, 1.0).left(), fsep),
                ],
                Stroke::new(1.0, theme::SEPARATOR),
            );

            let (kept, recycled) = preview_filter_counts(equips, rule);
            let preview_txt = xlqy_core::tr!("当前背包：保留 {} 件 · 回收 {} 件", kept, recycled);
            glass::label(
                ui,
                &frame,
                (wx + 14.0, fy + 8.0, ww - 28.0, 15.0),
                &preview_txt,
                9.2,
                if recycled > 0 {
                    theme::IOS_ORANGE
                } else {
                    theme::IOS_TEAL
                },
            );
            frame.record(
                "v3.filter.preview",
                PARENT,
                UiNodeKind::Text,
                (wx + 14.0, fy + 8.0, ww - 28.0, 15.0),
                vec![glass::text_trace(
                    &preview_txt,
                    "v3.filter.preview",
                    9.2,
                    theme::IOS_TEAL,
                )],
                None,
            );

            if glass_pill_button(
                ui,
                &mut frame,
                PARENT,
                "v3.filter.save",
                (wx + ww - 186.0, wy + wh - 30.0, 68.0, 22.0),
                xlqy_core::tr!("保存"),
                false,
                true,
            ) {
                frame.events.push(UiEvent::V3Action(
                    V3ActionRequest::UpdateEquipFilterRule(rule.clone()),
                ));
            }
            let save_rec_lbl = xlqy_core::tr!("保存并回收({})", recycled);
            if glass_pill_button(
                ui,
                &mut frame,
                PARENT,
                "v3.filter.save_and_recycle",
                (wx + ww - 112.0, wy + wh - 30.0, 98.0, 22.0),
                &save_rec_lbl,
                true,
                true,
            ) {
                frame.events.push(UiEvent::V3Action(
                    V3ActionRequest::UpdateEquipFilterRule(rule.clone()),
                ));
                frame
                    .events
                    .push(UiEvent::V3Action(V3ActionRequest::OneClickRecycle));
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use xlqy_core::v3_ui::UiAffixLine;

    fn sample_bag_equips() -> Vec<UiEquipEntry> {
        vec![
            UiEquipEntry {
                item_uid: 1,
                name: "太古神剑".into(),
                slot_kind: 7,
                tier: 4,
                level: 80,
                enhance_stars: 0,
                affixes: vec![UiAffixLine {
                    id: "lifesteal".into(),
                    label: "攻击吸血".into(),
                    value: 6,
                    unit: "%".into(),
                    is_gold: true,
                }],
                enchant_label: None,
                enchant_remaining_secs: 0,
            },
            UiEquipEntry {
                item_uid: 2,
                name: "青铜铁剑".into(),
                slot_kind: 7,
                tier: 0,
                level: 50,
                enhance_stars: 0,
                affixes: vec![],
                enchant_label: None,
                enchant_remaining_secs: 0,
            },
            UiEquipEntry {
                item_uid: 3,
                name: "附魔玄铁盔".into(),
                slot_kind: 1,
                tier: 1,
                level: 50,
                enhance_stars: 0,
                affixes: vec![],
                enchant_label: Some("破军".into()),
                enchant_remaining_secs: 3600,
            },
        ]
    }

    #[test]
    fn filter_modal_clears_inventory_has_zero_overlap_updates_live_preview_and_emits_save_recycle() {
        // Zero overlap with classic right-docked bag (x=490..799)
        assert!(
            WINDOW.0 + WINDOW.2 < crate::screen_ui::inventory::layout::WINDOW.0,
            "filter modal right edge {} must clear inventory left {}",
            WINDOW.0 + WINDOW.2,
            crate::screen_ui::inventory::layout::WINDOW.0
        );

        let equips = sample_bag_equips();
        let mut state = V3HudState::default();
        state.equip_filter_open = true;
        state.filter_rule_draft = UiEquipFilterRule::preset_divine_only();
        // With divine_only + protect_enchanted=true: item 1 (Divine) & item 3 (Enchanted) kept, item 2 recycled!
        assert_eq!(preview_filter_counts(&equips, &state.filter_rule_draft), (2, 1));

        let ctx = egui::Context::default();
        let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let plane = SourcePlane::from_viewport(bounds);
        let mut trace = UiRenderTree::default();
        let mut events = Vec::new();
        let mut interactive = Vec::new();
        let _ = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                ..Default::default()
            },
            |_| {
                draw(
                    &ctx,
                    plane,
                    &equips,
                    &mut state,
                    &mut interactive,
                    &mut events,
                    &mut trace,
                );
            },
        );

        // Live preview text matches (2 kept, 1 recycled) and zero forbidden copy!
        let preview = trace
            .nodes
            .iter()
            .find(|n| n.id == "v3.filter.preview")
            .and_then(|n| {
                n.paint.iter().find_map(|p| match p {
                    xlqy_testkit::UiPaintTrace::Text { value, .. } => Some(value.as_str()),
                    _ => None,
                })
            })
            .expect("missing preview node");
        assert_eq!(preview, "当前背包：保留 2 件 · 回收 1 件");
        for node in &trace.nodes {
            for p in &node.paint {
                if let xlqy_testkit::UiPaintTrace::Text { value, .. } = p {
                    assert!(!value.contains("寻道大千"), "forbidden copy found: {value}");
                }
            }
        }

        // Zero overlap across all modal buttons
        let btns: Vec<_> = trace
            .nodes
            .iter()
            .filter(|n| n.kind == UiNodeKind::Button && n.rect.is_some())
            .collect();
        for i in 0..btns.len() {
            for j in (i + 1)..btns.len() {
                let a = btns[i].rect.unwrap();
                let b = btns[j].rect.unwrap();
                let overlap = a.x < b.x + b.width
                    && a.x + a.width > b.x
                    && a.y < b.y + b.height
                    && a.y + a.height > b.y;
                assert!(
                    !overlap,
                    "filter modal buttons {} and {} overlap: {:?} vs {:?}",
                    btns[i].id, btns[j].id, a, b
                );
            }
        }

        // Click 保存并回收(1) -> emits UpdateEquipFilterRule + OneClickRecycle!
        let save_rec = trace
            .nodes
            .iter()
            .find(|n| n.id == "v3.filter.save_and_recycle")
            .and_then(|n| n.rect)
            .expect("missing save_and_recycle button");
        let pt = egui::pos2(
            (save_rec.x as f32 + save_rec.width as f32 * 0.5) / 100.0,
            (save_rec.y as f32 + save_rec.height as f32 * 0.5) / 100.0,
        );
        for step in [None, Some(true), Some(false)] {
            let mut tr = UiRenderTree::default();
            let mut evs = vec![egui::Event::PointerMoved(pt)];
            if let Some(pressed) = step {
                evs.push(egui::Event::PointerButton {
                    pos: pt,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            let _ = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    events: evs,
                    ..Default::default()
                },
                |_| {
                    let mut inter = Vec::new();
                    draw(&ctx, plane, &equips, &mut state, &mut inter, &mut events, &mut tr);
                },
            );
        }
        assert!(events
            .iter()
            .any(|e| matches!(e, UiEvent::V3Action(V3ActionRequest::UpdateEquipFilterRule(_)))));
        assert!(events
            .iter()
            .any(|e| matches!(e, UiEvent::V3Action(V3ActionRequest::OneClickRecycle))));
    }
}
