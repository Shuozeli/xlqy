//! What the 【系】 box can be told: how high it is, which kinds of line it
//! leaves out, and to empty it. The rules are `xlqy_core::chat_window::SystemBox`.
use bevy_egui::egui::{self, Color32};
use xlqy_core::chat_window::{kind_label, HIDEABLE_KINDS, MAX_ROWS, MIN_ROWS};
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

use super::super::{tooltip, HudFrame};
use super::log::LINE_HEIGHT;
use crate::ui::{UiEvent, UiModel};

/// Behind the ends of the lines, where the map shows.
const BUTTON_X: f32 = 493.0;
const MENU_WIDTH: f32 = 108.0;
const MENU_ROW: f32 = 16.0;
const INK: Color32 = Color32::from_rgb(198, 162, 92);

/// The grip on the upper edge of the box, whose first row begins at `top`.
pub(super) fn draw_edge(ui: &mut egui::Ui, frame: &mut HudFrame<'_>, model: &UiModel, top: f32) {
    let source = (221.0, top - 3.0, 60.0, 6.0);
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
        let bottom = top + f32::from(model.chat_window.system_box.rows()) * LINE_HEIGHT;
        let rows = ((bottom - frame.plane.source_point(pointer).1) / LINE_HEIGHT).round();
        let rows = rows.clamp(f32::from(MIN_ROWS), f32::from(MAX_ROWS)) as u8;
        if rows != model.chat_window.system_box.rows() {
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
    event: UiEvent,
}

fn entries(model: &UiModel) -> Vec<Entry> {
    let system_box = &model.chat_window.system_box;
    let mut entries = vec![Entry {
        id: "short".into(),
        label: xlqy_core::tr!("精简"),
        checked: Some(system_box.is_short()),
        event: UiEvent::SystemBoxShort,
    }];
    entries.extend(HIDEABLE_KINDS.into_iter().enumerate().map(|(index, kind)| Entry {
        id: format!("kind.{index}"),
        label: kind_label(kind),
        checked: Some(!system_box.hides(kind)),
        event: UiEvent::SystemBoxKind(kind),
    }));
    entries.push(Entry {
        id: "clear".into(),
        label: xlqy_core::tr!("清空"),
        checked: None,
        event: UiEvent::SystemBoxClear,
    });
    entries
}

pub(super) fn draw_menu(ui: &mut egui::Ui, frame: &mut HudFrame<'_>, model: &UiModel, top: f32) {
    let button = draw_button(ui, frame, model, top);
    if !model.chat_window.system_box.menu_open {
        return;
    }
    let entries = entries(model);
    let height = entries.len() as f32 * MENU_ROW + 4.0;
    let panel_source = (BUTTON_X + 16.0, 533.0 - height, MENU_WIDTH, height);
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
    for (index, entry) in entries.into_iter().enumerate() {
        let y = panel_source.1 + 2.0 + index as f32 * MENU_ROW;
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

fn draw_entry(ui: &mut egui::Ui, frame: &mut HudFrame<'_>, entry: Entry, source: (f32, f32, f32, f32)) {
    let row = frame.rect(source.0, source.1, source.2, source.3);
    let id = format!("hud.system-log.menu.{}", entry.id);
    let response = frame.interact(ui, &id, row);
    let ink = if response.hovered() { Color32::YELLOW } else { Color32::WHITE };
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
fn draw_button(ui: &mut egui::Ui, frame: &mut HudFrame<'_>, model: &UiModel, top: f32) -> egui::Rect {
    let id = "hud.system-log.filter";
    let source = (BUTTON_X, top + 1.0, 13.0, 13.0);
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
