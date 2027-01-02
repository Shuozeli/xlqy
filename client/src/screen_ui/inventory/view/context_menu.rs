//! Shared opaque dark-jade & burnished-bronze context menu renderer for both
//! ordinary bag (`item_menu`) and V3 bag (`v3_menu`) items.

use super::*;

pub(super) const MENU_WIDTH: f32 = 98.0;
const MENU_ROW_X: f32 = 4.0;
const MENU_ROW_Y: f32 = 4.0;
const MENU_ROW_W: f32 = 90.0;
const MENU_ROW_H: f32 = 22.0;

/// 100% opaque dark-jade backing so bright gold text or bottom toolbars behind
/// the menu never bleed through.
pub(crate) const MENU_BG: Color32 = Color32::from_rgb(12, 22, 26);
const MENU_ROW_HOVER: Color32 = Color32::from_rgb(34, 58, 65);

pub(super) fn menu_source(x: f32, y: f32, row_count: usize) -> SourceRect {
    let height = (row_count.max(1) as f32 * MENU_ROW_H + 8.0).max(30.0);
    (
        x.clamp(4.0, 796.0 - MENU_WIDTH),
        y.clamp(18.0, 592.0 - height),
        MENU_WIDTH,
        height,
    )
}

pub(super) fn paint_menu_panel(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    source: SourceRect,
    panel_id: &str,
    role: &'static str,
) -> Rect {
    let s = frame.plane.scale;
    let rect = frame.rect(source.0, source.1, source.2, source.3);
    fx::paint_drop_shadow(ui.painter(), rect, 4.0 * s, 4.0 * s);
    ui.painter().rect_filled(rect, 4.0 * s, MENU_BG);
    ui.painter().rect_stroke(
        rect,
        4.0 * s,
        Stroke::new(1.0 * s, BRONZE_EDGE),
        StrokeKind::Inside,
    );
    frame.record(
        panel_id,
        "ui.screen-tree",
        UiNodeKind::Panel,
        source,
        Vec::new(),
        Some(role),
    );
    frame.resolve_geometry(panel_id, Some(source), Some(source));
    rect
}

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_menu_row(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    source: SourceRect,
    row_idx: usize,
    id: &str,
    parent_id: &str,
    label: &str,
    accent: bool,
    enabled: bool,
) -> egui::Response {
    let s = frame.plane.scale;
    let row_source = (
        source.0 + MENU_ROW_X,
        source.1 + MENU_ROW_Y + row_idx as f32 * MENU_ROW_H,
        MENU_ROW_W,
        MENU_ROW_H,
    );
    let physical = frame.rect(row_source.0, row_source.1, row_source.2, row_source.3);
    let response = frame.interact(ui, id, physical);
    if enabled && response.hovered() {
        ui.painter().rect_filled(
            physical,
            CornerRadius::same((3.0 * s) as u8),
            MENU_ROW_HOVER,
        );
    }
    let color = if !enabled {
        MUTED_JADE
    } else if response.hovered() {
        GOLD_BRIGHT
    } else if accent {
        CYAN_ENCHANT
    } else {
        IVORY_INK
    };
    ui.painter().text(
        physical.center(),
        Align2::CENTER_CENTER,
        label,
        glass::font(frame, 10.0),
        color,
    );
    frame.record(
        id,
        parent_id,
        UiNodeKind::Button,
        row_source,
        vec![UiPaintTrace::Text {
            value: label.into(),
            role: id.into(),
            font_size_centi: 1000,
            color: format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b()),
        }],
        Some(if enabled { "typed_ui_event" } else { "disabled" }),
    );
    frame.observe_interaction(
        id,
        response.hovered(),
        response.is_pointer_button_down_on(),
    );
    frame.resolve_geometry(id, Some(row_source), Some(row_source));
    response
}

pub(super) fn should_dismiss(ui: &egui::Ui, rect: Rect) -> bool {
    let clicked_outside = ui.input(|input| {
        input.pointer.any_click()
            && input
                .pointer
                .latest_pos()
                .is_some_and(|position| !rect.contains(position))
    });
    clicked_outside || ui.input(|input| input.key_pressed(egui::Key::Escape))
}
