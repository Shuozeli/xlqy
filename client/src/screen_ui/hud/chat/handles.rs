//! The handles alone capture the pointer. Ordinary text stays click-through.
use bevy_egui::egui::{self, Color32, CursorIcon};
use xlqy_core::chat_window::hud_place::{LINE_HEIGHT, SCROLLBAR_WIDTH};
use xlqy_core::chat_window::{HudChatPlace, MIN_ROWS};
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

use super::super::{tooltip, HudFrame};
use crate::ui::{UiEvent, UiModel};

const INK: Color32 = Color32::from_rgb(224, 186, 109);
type Bounds = (f32, f32, f32, f32);

#[derive(Clone, Copy, PartialEq)]
enum Grip {
    Move,
    Top,
    Left,
    Right,
    Corner,
}

impl Grip {
    fn details(self) -> (&'static str, CursorIcon, &'static str) {
        match self {
            Self::Move => {
                ("hud.chat-log.handle.move", CursorIcon::Grab, xlqy_core::tr!("拖动移动聊天窗，双击恢复默认"))
            }
            Self::Top => {
                ("hud.chat-log.handle.top", CursorIcon::ResizeVertical, xlqy_core::tr!("上下拖动调整聊天行数"))
            }
            Self::Left => {
                ("hud.chat-log.handle.left", CursorIcon::ResizeHorizontal, xlqy_core::tr!("左右拖动调整聊天窗宽度"))
            }
            Self::Right => {
                ("hud.chat-log.handle.right", CursorIcon::ResizeHorizontal, xlqy_core::tr!("左右拖动调整聊天窗宽度"))
            }
            Self::Corner => {
                ("hud.chat-log.handle.corner", CursorIcon::ResizeNeSw, xlqy_core::tr!("拖动同时调整宽度和行数"))
            }
        }
    }

    fn paint(self, ui: &egui::Ui, rect: egui::Rect, active: bool, scale: f32) {
        let c = rect.center();
        let ink = if active { INK } else { INK.gamma_multiply(0.65) };
        let stroke = (scale.max(1.0), ink);
        let painter = ui.painter();
        if active {
            painter.rect_filled(rect, 2.0, Color32::from_black_alpha(125));
        }
        match self {
            Self::Left | Self::Right => {
                let h = if active { rect.height() / 2.0 } else { 13.0 * scale };
                painter.vline(c.x, c.y - h..=c.y + h, stroke);
            }
            Self::Corner => {
                let r = rect.shrink(2.0 * scale);
                painter.line_segment([r.left_top(), r.right_top()], stroke);
                painter.line_segment([r.right_top(), r.right_bottom()], stroke);
            }
            Self::Move => {
                for dy in [-scale, scale] {
                    painter.hline(c.x - 14.0 * scale..=c.x + 14.0 * scale, c.y + dy, stroke);
                }
            }
            Self::Top => {
                let w = if active { rect.width() / 2.0 } else { 28.0 * scale };
                painter.hline(c.x - w..=c.x + w, c.y, stroke);
            }
        }
    }
}

pub(super) fn draw(
    ui: &mut egui::Ui,
    frame: &mut HudFrame<'_>,
    model: &UiModel,
    place: HudChatPlace,
    sys: u8,
    top: f32,
) {
    let compact = model.chat_window.hud_compact();
    if model.chat_window.hud_folded() {
        button(
            ui,
            frame,
            "hud.chat-log.expand",
            xlqy_core::tr!("展开聊天"),
            (place.x, place.bottom - 18.0, 68.0, 18.0),
            UiEvent::HudChatFold(false),
        );
        return;
    }
    let text = place.x + SCROLLBAR_WIDTH;
    let right = place.right_edge();
    let span = place.width - 104.0;
    let height = place.bottom - top;
    let label = if compact { xlqy_core::tr!("常规") } else { xlqy_core::tr!("紧凑") };
    button(
        ui,
        frame,
        "hud.chat-log.compact",
        label,
        (right - 102.0, top - 12.0, 48.0, 12.0),
        UiEvent::HudChatCompact(!compact),
    );
    button(
        ui,
        frame,
        "hud.chat-log.fold",
        xlqy_core::tr!("收起"),
        (right - 52.0, top - 12.0, 40.0, 12.0),
        UiEvent::HudChatFold(true),
    );
    let grips = [
        (Grip::Top, (text, top - 12.0, span, 4.0)),
        (Grip::Move, (text, top - 8.0, span, 8.0)),
        (Grip::Left, (place.x, top, LEFT_GRIP, height)),
        (Grip::Right, (right - 3.0, top, 4.0, height)),
        (Grip::Corner, (right - 10.0, top - 12.0, 11.0, 12.0)),
    ];
    for (grip, source) in grips {
        let (id, cursor, hint) = grip.details();
        let area = frame.rect(source.0, source.1, source.2, source.3);
        frame.interactive_rects.push(area);
        let sense = if grip == Grip::Move { egui::Sense::click_and_drag() } else { egui::Sense::drag() };
        let response = ui.interact(area, egui::Id::new(id), sense);
        let active = response.hovered() || response.dragged();
        grip.paint(ui, area, active, frame.plane.scale);
        if active {
            ui.ctx().set_cursor_icon(if grip == Grip::Move && response.dragged() {
                CursorIcon::Grabbing
            } else {
                cursor
            });
        }
        if response.hovered() && !response.dragged() {
            tooltip::show(ui, frame, id, "hud.chat-log", hint, &response, true);
        }
        if grip == Grip::Move && response.double_clicked() {
            let (default, rows) = if compact {
                (HudChatPlace::compact(), MIN_ROWS)
            } else {
                (HudChatPlace::default(), xlqy_core::chat_window::SystemBox::default().rows())
            };
            frame.events.push(UiEvent::SystemBoxRows(rows));
            frame.events.push(UiEvent::HudChatPlace(default));
        } else if response.dragged() {
            drag(ui, frame, &response, grip, place, sys);
        }
        frame.record(id, "hud.chat-log", UiNodeKind::Button, source, Vec::new(), Some("typed_drag_event"));
    }
}

// Reserve the outer strip even when the chat is flush with the screen edge.
pub(super) const LEFT_GRIP: f32 = 4.0;

fn drag(ui: &egui::Ui, frame: &mut HudFrame<'_>, response: &egui::Response, grip: Grip, place: HudChatPlace, sys: u8) {
    let Some(origin) = ui.input(|i| i.pointer.press_origin()) else { return };
    let Some(pointer) = response.interact_pointer_pos() else { return };
    let key = response.id.with("press-layout");
    if response.drag_started() {
        ui.data_mut(|d| d.insert_temp(key, place));
    }
    // Total travel from press keeps the opposite edge fixed, including after
    // a clamp. It also avoids counting the top handle's height as an extra row.
    let start = ui.data(|d| d.get_temp::<HudChatPlace>(key)).unwrap_or(place);
    let delta = (pointer - origin) / frame.plane.scale;
    let rows = (f32::from(start.chat_rows) - delta.y / LINE_HEIGHT).round() as u8;
    let scale = frame.plane.ui_scale();
    let next = match grip {
        Grip::Move => start.moved((delta.x, delta.y), sys, scale),
        Grip::Top => start.with_chat_rows(rows, sys, scale),
        Grip::Left => start.resized_left(delta.x, sys, scale),
        Grip::Right => start.resized_width(delta.x, sys, scale),
        Grip::Corner => start.resized_top_right(delta.x, rows, sys, scale),
    };
    if next != place {
        frame.events.push(UiEvent::HudChatPlace(next));
    }
}

fn button(ui: &mut egui::Ui, frame: &mut HudFrame<'_>, id: &str, label: &str, source: Bounds, event: UiEvent) {
    let rect = frame.rect(source.0, source.1, source.2, source.3);
    let response = frame.interact(ui, id, rect);
    let color = if response.hovered() { Color32::WHITE } else { INK };
    ui.painter().rect_filled(rect, 2.0, Color32::from_rgba_unmultiplied(8, 20, 22, 180));
    ui.painter().with_clip_rect(rect).text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        crate::screen_ui::fonts::modern(10.5 * frame.plane.scale),
        color,
    );
    if response.clicked() {
        frame.events.push(event);
    }
    let paint =
        UiPaintTrace::Text { value: label.into(), role: id.into(), font_size_centi: 1050, color: "ui.text".into() };
    frame.record(id, "hud.chat-log", UiNodeKind::Button, source, vec![paint], Some("typed_ui_event"));
}
