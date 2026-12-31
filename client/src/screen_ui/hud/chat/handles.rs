//! Four subtle interactive drag handles for the in-game HUD chat window:
//! 1. Top drag bar (`handle.move`): drag to reposition, double-click to reset.
//! 2. Top resize edge (`handle.top`): drag vertically to adjust `chat_rows`.
//! 3. Right resize edge (`handle.right`): drag horizontally to adjust `width`.
//! 4. Top-right corner (`handle.corner`): simultaneous width + height resize.
//!
//! Only these 4 handle rectangles are registered in `frame.interactive_rects` —
//! plain non-link chat text remains click-through to the world map.

use bevy_egui::egui::{self, Color32};
use xlqy_core::chat_window::hud_place::{LINE_HEIGHT, SCROLLBAR_WIDTH};
use xlqy_core::chat_window::HudChatPlace;
use xlqy_testkit::UiNodeKind;

use super::super::{tooltip, HudFrame};
use crate::ui::{UiEvent, UiModel};

const INK: Color32 = Color32::from_rgb(198, 162, 92);

pub(super) fn draw(
    ui: &mut egui::Ui,
    frame: &mut HudFrame<'_>,
    _model: &UiModel,
    place: HudChatPlace,
    effective_system_rows: u8,
    chat_top: f32,
) {
    let ui_scale = frame.plane.ui_scale();
    let text_left = place.x + SCROLLBAR_WIDTH;
    let right = place.right_edge();
    let chat_bottom = place.chat_bottom(effective_system_rows);
    let top_span = (place.width - 10.0).max(20.0);

    draw_top_resize(
        ui,
        frame,
        place,
        effective_system_rows,
        ui_scale,
        chat_bottom,
        (text_left, chat_top - 12.0, top_span, 4.0),
    );
    draw_move_bar(
        ui,
        frame,
        place,
        effective_system_rows,
        ui_scale,
        (text_left, chat_top - 8.0, top_span, 7.0),
    );
    draw_right_resize(
        ui,
        frame,
        place,
        effective_system_rows,
        ui_scale,
        (right - 3.0, chat_top, 4.0, (place.bottom - chat_top).max(LINE_HEIGHT)),
    );
    draw_corner_resize(
        ui,
        frame,
        place,
        effective_system_rows,
        ui_scale,
        chat_bottom,
        (right - 10.0, chat_top - 12.0, 11.0, 12.0),
    );
}

fn draw_move_bar(
    ui: &mut egui::Ui,
    frame: &mut HudFrame<'_>,
    place: HudChatPlace,
    effective_system_rows: u8,
    ui_scale: f32,
    source: (f32, f32, f32, f32),
) {
    let id = "hud.chat-log.handle.move";
    let area = frame.rect(source.0, source.1, source.2, source.3);
    frame.interactive_rects.push(area);
    let response = ui.interact(area, egui::Id::new(id), egui::Sense::click_and_drag());
    let active = response.hovered() || response.dragged();
    if response.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    } else if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    }
    let mid_x = source.0 + source.2 * 0.5;
    let mid_y = source.1 + source.3 * 0.5;
    if active {
        let pill = frame.rect(mid_x - 22.0, source.1 + 0.5, 44.0, source.3 - 1.0);
        ui.painter()
            .rect_filled(pill, 2.0, Color32::from_rgba_unmultiplied(8, 20, 22, 165));
        for dy in [-1.0, 1.0] {
            let seg = frame.rect(mid_x - 14.0, mid_y + dy, 28.0, 0.0);
            ui.painter()
                .line_segment([seg.left_top(), seg.right_top()], (1.0, INK));
        }
    } else {
        let seg = frame.rect(mid_x - 12.0, mid_y, 24.0, 0.0);
        ui.painter().line_segment(
            [seg.left_top(), seg.right_top()],
            (1.0, INK.gamma_multiply(0.30)),
        );
    }

    if response.double_clicked() {
        frame
            .events
            .push(UiEvent::HudChatPlace(HudChatPlace::default()));
    } else if response.dragged() {
        let delta = response.drag_delta() / frame.plane.scale;
        if delta != egui::Vec2::ZERO {
            let next = place.moved((delta.x, delta.y), effective_system_rows, ui_scale);
            if next != place {
                frame.events.push(UiEvent::HudChatPlace(next));
            }
        }
    }
    if response.hovered() && !response.dragged() {
        tooltip::show(
            ui,
            frame,
            id,
            "hud.chat-log",
            xlqy_core::tr!("拖动移动聊天窗，双击恢复默认"),
            &response,
            true,
        );
    }
    frame.record(
        id,
        "hud.chat-log",
        UiNodeKind::Button,
        source,
        Vec::new(),
        Some("typed_drag_event"),
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_top_resize(
    ui: &mut egui::Ui,
    frame: &mut HudFrame<'_>,
    place: HudChatPlace,
    effective_system_rows: u8,
    ui_scale: f32,
    chat_bottom: f32,
    source: (f32, f32, f32, f32),
) {
    let id = "hud.chat-log.handle.top";
    let area = frame.rect(source.0, source.1, source.2, source.3);
    frame.interactive_rects.push(area);
    let response = ui.interact(area, egui::Id::new(id), egui::Sense::drag());
    let active = response.hovered() || response.dragged();
    if active {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
        let line = frame.rect(source.0, source.1 + 2.0, source.2, 0.0);
        ui.painter()
            .line_segment([line.left_top(), line.right_top()], (1.0, INK));
    }
    if let Some(pointer) = response.interact_pointer_pos().filter(|_| response.dragged()) {
        let rows = rows_from_pointer_y(chat_bottom, frame.plane.source_point(pointer).1);
        let next = place.with_chat_rows(rows, effective_system_rows, ui_scale);
        if next != place {
            frame.events.push(UiEvent::HudChatPlace(next));
        }
    }
    frame.record(
        id,
        "hud.chat-log",
        UiNodeKind::Button,
        source,
        Vec::new(),
        Some("typed_drag_event"),
    );
}

fn draw_right_resize(
    ui: &mut egui::Ui,
    frame: &mut HudFrame<'_>,
    place: HudChatPlace,
    effective_system_rows: u8,
    ui_scale: f32,
    source: (f32, f32, f32, f32),
) {
    let id = "hud.chat-log.handle.right";
    let area = frame.rect(source.0, source.1, source.2, source.3);
    frame.interactive_rects.push(area);
    let response = ui.interact(area, egui::Id::new(id), egui::Sense::drag());
    let active = response.hovered() || response.dragged();
    if active {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        let line = frame.rect(source.0 + 2.0, source.1, 0.0, source.3);
        ui.painter()
            .line_segment([line.left_top(), line.left_bottom()], (1.0, INK));
    }
    if response.dragged() {
        let dx = response.drag_delta().x / frame.plane.scale;
        if dx != 0.0 {
            let next = place.resized_width(dx, effective_system_rows, ui_scale);
            if next != place {
                frame.events.push(UiEvent::HudChatPlace(next));
            }
        }
    }
    frame.record(
        id,
        "hud.chat-log",
        UiNodeKind::Button,
        source,
        Vec::new(),
        Some("typed_drag_event"),
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_corner_resize(
    ui: &mut egui::Ui,
    frame: &mut HudFrame<'_>,
    place: HudChatPlace,
    effective_system_rows: u8,
    ui_scale: f32,
    chat_bottom: f32,
    source: (f32, f32, f32, f32),
) {
    let id = "hud.chat-log.handle.corner";
    let area = frame.rect(source.0, source.1, source.2, source.3);
    frame.interactive_rects.push(area);
    let response = ui.interact(area, egui::Id::new(id), egui::Sense::drag());
    let active = response.hovered() || response.dragged();
    if active {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeNeSw);
    }
    let ink = if active { INK } else { INK.gamma_multiply(0.35) };
    let bracket = frame.rect(source.0 + 3.0, source.1 + 2.0, 6.0, 6.0);
    ui.painter()
        .line_segment([bracket.left_top(), bracket.right_top()], (1.0, ink));
    ui.painter()
        .line_segment([bracket.right_top(), bracket.right_bottom()], (1.0, ink));

    if response.dragged() {
        let dx = response.drag_delta().x / frame.plane.scale;
        let rows = response
            .interact_pointer_pos()
            .map_or(place.chat_rows, |pointer| {
                rows_from_pointer_y(chat_bottom, frame.plane.source_point(pointer).1)
            });
        let next = place.resized_top_right(dx, rows, effective_system_rows, ui_scale);
        if next != place {
            frame.events.push(UiEvent::HudChatPlace(next));
        }
    }
    frame.record(
        id,
        "hud.chat-log",
        UiNodeKind::Button,
        source,
        Vec::new(),
        Some("typed_drag_event"),
    );
}

fn rows_from_pointer_y(chat_bottom: f32, source_y: f32) -> u8 {
    ((chat_bottom - source_y) / LINE_HEIGHT)
        .round()
        .clamp(
            f32::from(HudChatPlace::MIN_CHAT_ROWS),
            f32::from(HudChatPlace::MAX_CHAT_ROWS),
        ) as u8
}
