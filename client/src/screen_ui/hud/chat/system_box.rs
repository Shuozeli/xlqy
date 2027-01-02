//! What the 【系】 box can be told: how high it is, which kinds of line it
//! leaves out, and to empty it. The rules are `xlqy_core::chat_window::SystemBox`.
use bevy_egui::egui::{self, Color32};
use xlqy_core::chat_window::hud_place::{FREE, SCROLLBAR_WIDTH};
use xlqy_core::chat_window::{
    kind_color_rgb, kind_label, HudChatPlace, SystemFilterPreset, HIDEABLE_KINDS, MAX_ROWS,
    MIN_ROWS,
};
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

use super::super::{tooltip, HudFrame};
use super::log::LINE_HEIGHT;
use crate::ui::{UiEvent, UiModel};

const BUTTON_SIZE: f32 = 13.0;
const MENU_WIDTH: f32 = 128.0;
const MENU_ROW: f32 = 16.0;
const PRESET_ROW: f32 = 19.0;
const INK: Color32 = Color32::from_rgb(198, 162, 92);

/// Computes the filter button and popover menu source rects for `place`.
/// Flips the popover menu to the left of the button whenever opening right
/// would clip past the scaled edge of the bottom-left anchored HUD.
pub(super) fn filter_layout(
    place: HudChatPlace,
    top: f32,
    menu_height: f32,
    ui_scale: f32,
) -> ((f32, f32, f32, f32), (f32, f32, f32, f32)) {
    let scale = ui_scale.max(1.0);
    let right = FREE.2 / scale;
    let upper = FREE.3 - (FREE.3 - FREE.1) / scale;
    let button_x = (place.right_edge() + 2.0).min(right - BUTTON_SIZE - 5.0);
    let button = (button_x, top + 1.0, BUTTON_SIZE, BUTTON_SIZE);
    let right_menu_x = button_x + 16.0;
    let menu_x = if right_menu_x + MENU_WIDTH <= right {
        right_menu_x
    } else {
        (button_x - MENU_WIDTH - 3.0).max(FREE.0)
    };
    let menu_y = (place.bottom - 2.0 - menu_height).clamp(upper, FREE.3 - menu_height);
    let menu = (menu_x, menu_y, MENU_WIDTH, menu_height);
    (button, menu)
}

/// The grip on the upper edge of the box, whose first row begins at `top`.
pub(super) fn draw_edge(
    ui: &mut egui::Ui,
    frame: &mut HudFrame<'_>,
    model: &UiModel,
    place: HudChatPlace,
    top: f32,
) {
    let center_x = place.x + SCROLLBAR_WIDTH + place.width * 0.5;
    let source = (center_x - 30.0, top - 3.0, 60.0, 6.0);
    let area = frame.rect(source.0, source.1, source.2, source.3);
    frame.interactive_rects.push(area);
    let response = ui.interact(area, egui::Id::new("hud.system-log.edge"), egui::Sense::drag());
    let held = response.hovered() || response.dragged();
    if held {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
    }
    let ink = if held { INK } else { INK.gamma_multiply(0.45) };
    for y in [top - 1.0, top + 1.0] {
        let line = frame.rect(source.0 + 18.0, y, 24.0, 0.0);
        ui.painter().line_segment([line.left_top(), line.right_top()], (1.0, ink));
    }
    if let Some(pointer) = response.interact_pointer_pos().filter(|_| response.dragged()) {
        let bottom = top + f32::from(model.chat_window.hud_rows()) * LINE_HEIGHT;
        let rows = ((bottom - frame.plane.source_point(pointer).1) / LINE_HEIGHT).round();
        let rows = rows.clamp(f32::from(MIN_ROWS), f32::from(MAX_ROWS)) as u8;
        if rows != model.chat_window.hud_rows() {
            frame.events.push(UiEvent::SystemBoxRows(rows));
        }
    }
    frame.record(
        "hud.system-log.edge",
        "hud.system-log",
        UiNodeKind::Button,
        source,
        Vec::new(),
        Some("typed_drag_event"),
    );
}

struct Entry {
    id: String,
    label: &'static str,
    /// The box in front of it; `None` for something that is done at once.
    checked: Option<bool>,
    tint: Option<Color32>,
    event: UiEvent,
}

fn entries(model: &UiModel) -> Vec<Entry> {
    let system_box = &model.chat_window.system_box;
    let mut entries: Vec<Entry> = HIDEABLE_KINDS
        .into_iter()
        .enumerate()
        .map(|(index, kind)| {
            let (r, g, b) = kind_color_rgb(kind);
            Entry {
                id: format!("kind.{index}"),
                label: kind_label(kind),
                checked: Some(!system_box.hides(kind)),
                tint: Some(Color32::from_rgb(r, g, b)),
                event: UiEvent::SystemBoxKind(kind),
            }
        })
        .collect();
    entries.push(Entry {
        id: "clear".into(),
        label: xlqy_core::tr!("清空"),
        checked: None,
        tint: None,
        event: UiEvent::SystemBoxClear,
    });
    entries
}

pub(super) fn draw_menu(
    ui: &mut egui::Ui,
    frame: &mut HudFrame<'_>,
    model: &UiModel,
    place: HudChatPlace,
    top: f32,
) {
    let entries = entries(model);
    let height = PRESET_ROW + 4.0 + entries.len() as f32 * MENU_ROW + 4.0;
    let (button_source, panel_source) = filter_layout(place, top, height, frame.plane.ui_scale());
    let button = draw_button(ui, frame, model, button_source);
    if !model.chat_window.system_box.menu_open {
        return;
    }
    let panel = frame.rect(panel_source.0, panel_source.1, panel_source.2, panel_source.3);
    ui.painter().rect_filled(panel, 0.0, Color32::from_rgb(8, 20, 22));
    ui.painter().rect_stroke(panel, 0.0, (1.0, INK), egui::StrokeKind::Inside);
    frame.claim_surface(ui, "hud.system-log.menu", panel);
    let id = "hud.system-log.menu";
    frame.record(
        id,
        "hud.system-log",
        UiNodeKind::Panel,
        panel_source,
        Vec::new(),
        Some("typed_ui_event"),
    );
    draw_presets(ui, frame, model, (panel_source.0 + 2.0, panel_source.1 + 3.0, MENU_WIDTH - 4.0, PRESET_ROW - 2.0));
    let sep_y = panel_source.1 + PRESET_ROW + 2.5;
    let sep = frame.rect(panel_source.0 + 4.0, sep_y, MENU_WIDTH - 8.0, 0.0);
    ui.painter().line_segment([sep.left_top(), sep.right_top()], (1.0, INK.gamma_multiply(0.45)));
    for (index, entry) in entries.into_iter().enumerate() {
        let y = panel_source.1 + PRESET_ROW + 5.0 + index as f32 * MENU_ROW;
        draw_entry(ui, frame, entry, (panel_source.0 + 1.0, y, MENU_WIDTH - 2.0, MENU_ROW));
    }
    let pressed_beside = ui.input(|input| {
        input.pointer.any_pressed()
            && input
                .pointer
                .interact_pos()
                .is_some_and(|at| !panel.contains(at) && !button.contains(at))
    });
    if pressed_beside {
        frame.events.push(UiEvent::SystemBoxMenu);
    }
}

fn draw_presets(ui: &mut egui::Ui, frame: &mut HudFrame<'_>, model: &UiModel, source: (f32, f32, f32, f32)) {
    let active = model.chat_window.system_box.active_preset();
    let presets = [
        (SystemFilterPreset::All, "preset.all", UiEvent::SystemBoxPreset(SystemFilterPreset::All)),
        (SystemFilterPreset::Compact, "short", UiEvent::SystemBoxShort),
        (SystemFilterPreset::Important, "preset.important", UiEvent::SystemBoxPreset(SystemFilterPreset::Important)),
    ];
    let gap = 2.0;
    let btn_w = (source.2 - gap * 2.0) / 3.0;
    for (i, (preset, suffix, event)) in presets.into_iter().enumerate() {
        let x = source.0 + i as f32 * (btn_w + gap);
        let btn_src = (x, source.1, btn_w, source.3);
        let rect = frame.rect(btn_src.0, btn_src.1, btn_src.2, btn_src.3);
        let id = format!("hud.system-log.menu.{suffix}");
        let response = frame.interact(ui, &id, rect);
        let selected = active == Some(preset);
        let fill = if selected {
            Color32::from_rgb(176, 138, 64)
        } else if response.hovered() {
            Color32::from_rgb(28, 52, 56)
        } else {
            Color32::from_rgb(16, 34, 38)
        };
        let ink = if selected { Color32::from_rgb(14, 12, 8) } else { Color32::WHITE };
        ui.painter().rect_filled(rect, 2.0, fill);
        ui.painter().rect_stroke(rect, 2.0, (1.0, INK.gamma_multiply(0.65)), egui::StrokeKind::Inside);
        let label = preset.label();
        ui.painter().with_clip_rect(rect).text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            crate::screen_ui::fonts::source(frame.plane.scale),
            ink,
        );
        if response.clicked() {
            frame.events.push(event);
        }
        let paint = UiPaintTrace::Text {
            value: label.into(),
            role: id.clone(),
            font_size_centi: 1200,
            color: "ui.text".into(),
        };
        frame.record(id, "hud.system-log.menu", UiNodeKind::Button, btn_src, vec![paint], Some("typed_ui_event"));
    }
}

fn draw_entry(ui: &mut egui::Ui, frame: &mut HudFrame<'_>, entry: Entry, source: (f32, f32, f32, f32)) {
    let row = frame.rect(source.0, source.1, source.2, source.3);
    let id = format!("hud.system-log.menu.{}", entry.id);
    let response = frame.interact(ui, &id, row);
    let ink = if response.hovered() {
        Color32::YELLOW
    } else {
        entry.tint.unwrap_or(Color32::WHITE)
    };
    if let Some(checked) = entry.checked {
        let check = frame.rect(source.0 + 5.0, source.1 + 3.0, 10.0, 10.0);
        ui.painter().rect_stroke(check, 0.0, (1.0, Color32::GRAY), egui::StrokeKind::Inside);
        if checked {
            ui.painter()
                .line_segment([check.left_bottom(), check.right_top()], (1.0, Color32::LIGHT_GREEN));
        }
    }
    let text = frame.rect(source.0 + 21.0, source.1, source.2 - 22.0, source.3);
    ui.painter().with_clip_rect(row).text(
        text.left_center(),
        egui::Align2::LEFT_CENTER,
        entry.label,
        crate::screen_ui::fonts::source(frame.plane.scale),
        ink,
    );
    if response.clicked() {
        frame.events.push(entry.event);
    }
    let paint = UiPaintTrace::Text {
        value: entry.label.into(),
        role: id.clone(),
        font_size_centi: 1200,
        color: "ui.text".into(),
    };
    frame.record(
        id,
        "hud.system-log.menu",
        UiNodeKind::Button,
        source,
        vec![paint],
        Some("typed_ui_event"),
    );
}

/// A funnel; it is full while something is left out.
fn draw_button(
    ui: &mut egui::Ui,
    frame: &mut HudFrame<'_>,
    model: &UiModel,
    source: (f32, f32, f32, f32),
) -> egui::Rect {
    let id = "hud.system-log.filter";
    let area = frame.rect(source.0, source.1, source.2, source.3);
    let response = frame.interact(ui, id, area);
    let system_box = &model.chat_window.system_box;
    ui.painter().rect_filled(area, 2.0, Color32::from_rgba_unmultiplied(8, 20, 22, 170));
    let ink = if response.hovered() || system_box.menu_open {
        Color32::YELLOW
    } else {
        INK
    };
    let at = |x: f32, y: f32| frame.rect(source.0 + x, source.1 + y, 0.0, 0.0).min;
    let funnel = vec![at(2.5, 3.0), at(10.5, 3.0), at(7.5, 6.5), at(7.5, 10.5), at(5.5, 9.5), at(5.5, 6.5)];
    let hides = HIDEABLE_KINDS.iter().any(|kind| system_box.hides(*kind));
    let fill = if hides { ink } else { Color32::TRANSPARENT };
    let mark = egui::epaint::PathShape {
        points: funnel,
        closed: true,
        fill,
        stroke: egui::epaint::PathStroke::new(1.0, ink),
    };
    ui.painter().add(mark);
    if response.clicked() {
        frame.events.push(UiEvent::SystemBoxMenu);
    }
    frame.record(id, "hud.system-log", UiNodeKind::Button, source, Vec::new(), Some("typed_ui_event"));
    if !system_box.menu_open {
        tooltip::show(ui, frame, id, "hud.system-log", xlqy_core::tr!("系统消息筛选"), &response, true);
    }
    area
}
