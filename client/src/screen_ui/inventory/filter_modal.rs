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
    canonical_affix_specs, canonical_slot_labels, preview_bag_filter_counts, UiEquipFilterRule,
    V3ActionRequest,
};
use xlqy_core::{UiEvent, WorldSnapshot};
use xlqy_testkit::{UiNodeKind, UiRenderTree};

use crate::screen_ui::activity_hub::theme;
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, SourceRect};
use crate::screen_ui::root::SourcePlane;
use crate::screen_ui::v3_panels::{glass_pill_button, modal_close_button, tier_style, V3HudState};

mod rows;
use rows::{draw_affixes_and_locks, draw_presets_and_kinds, draw_thresholds};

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
    world: &WorldSnapshot,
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

            let (wx, wy, ww, _) = win_src;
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

            draw_presets_and_kinds(ui, &mut frame, rule);
            draw_thresholds(ui, &mut frame, rule);
            draw_affixes_and_locks(ui, &mut frame, rule);
            draw_footer(ui, &mut frame, rule, world);
        });
}

/// What the rule would do to the bag now, and the save buttons.
fn draw_footer(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    rule: &mut UiEquipFilterRule,
    world: &WorldSnapshot,
) {
    let (wx, wy, ww, wh) = WINDOW;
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

    let (kept, recycled) = preview_bag_filter_counts(&world.bag, &world.item_defs, rule);
    let preview_txt = xlqy_core::tr!("当前背包：保留 {} 件 · 回收 {} 件", kept, recycled);
    glass::label(
        ui,
        frame,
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
        frame,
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
        frame,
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
}

#[cfg(test)]
mod tests;
