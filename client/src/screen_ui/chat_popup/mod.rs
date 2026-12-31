//! The chat popup (`WindowId::Chat`, `docs/design/chat-popup.md`): the same
//! talk as in the small window with its history, a search and a tab per
//! channel and per person. What it lists is `xlqy_core::chat_window`.
//!
//! It takes no keys unless something is being typed in it, so the player can
//! go on walking and fighting while it is open.

mod input;
mod log;
mod people;
mod side;

#[cfg(test)]
mod tests;

use bevy_egui::egui::{self, Align2, Pos2};
use xlqy_core::{ChatFocus, UiEvent, UiModel, WindowId, WorldSnapshot};
use xlqy_testkit::{UiNodeKind, UiRenderTree};

use crate::screen_ui::activity_hub::theme;
use crate::screen_ui::glass::{self, Place, SourceRect};
use crate::screen_ui::{frame::ScreenFrame, root::SourcePlane};

/// The window's semantic id; its controls are `chat.popup.*`.
const PARENT: &str = "window.Chat";
const HEADER: f32 = 44.0;
const SIDE: f32 = 94.0;
const PAD: f32 = 8.0;
const INPUT: f32 = 22.0;

/// The popup is drawn from its upper left corner, so that dragging it stays
/// with the pointer at every 界面缩放 step.
fn placed(plane: SourcePlane, model: &UiModel) -> (SourcePlane, SourceRect) {
    let scale = plane.ui_scale();
    let place = model.chat_window.popup.fitted(scale);
    let corner = (place.x, place.y);
    (plane.anchored(corner, corner, scale), (place.x, place.y, place.width, place.height))
}

/// Whether the popup is open and covers a point of the screen.
pub(crate) fn covers(plane: SourcePlane, model: &UiModel, point: Pos2) -> bool {
    let (plane, window) = placed(plane, model);
    model.is_open(WindowId::Chat) && plane.rect(window.0, window.1, window.2, window.3).contains(point)
}

pub fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    world: &WorldSnapshot,
    model: &UiModel,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<UiEvent>,
    trace: &mut UiRenderTree,
) {
    let (plane, window) = placed(plane, model);
    let mut frame = ScreenFrame::new(plane, interactive_rects, events, trace);
    let area = frame.rect(window.0, window.1, window.2, window.3);
    egui::Area::new("xlqy.screen.chat-popup".into())
        .order(egui::Order::Foreground)
        .interactable(false)
        .fixed_pos(area.min)
        .default_size(area.size())
        .show(context, |ui| {
            ui.set_min_size(area.size());
            draw_inside(ui, &mut frame, world, model, window);
        });
}

fn draw_inside(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, world: &WorldSnapshot, model: &UiModel, window: SourceRect) {
    let (x, y, width, height) = window;
    frame.claim_surface(ui, PARENT, frame.rect(x, y, width, height));
    frame.record(
        PARENT,
        "ui.screen-tree",
        UiNodeKind::Window,
        window,
        Vec::new(),
        Some("screen_input_capture"),
    );
    glass::paint_sheet(ui, frame, window);
    draw_header(ui, frame, model, window);

    side::draw(
        ui,
        frame,
        world,
        model,
        (x + PAD, y + HEADER + 4.0, SIDE, height - HEADER - 4.0 - PAD),
    );
    let left = x + PAD + SIDE + 6.0;
    let body = (
        left,
        y + HEADER + 4.0,
        x + width - PAD - left,
        height - HEADER - 4.0 - INPUT - PAD - 6.0,
    );
    if model.chat_window.people_open {
        people::draw(ui, frame, world, model, body);
    } else {
        log::draw(ui, frame, world, model, body);
    }
    // The corner is the grip.
    let input = (left, y + height - PAD - INPUT, body.2 - 8.0, INPUT);
    input::draw(ui, frame, world, model, input);
    draw_grip(ui, frame, model, window);
}

/// Title, search, text size and ×; the rest of it moves the popup.
fn draw_header(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, model: &UiModel, (x, y, width, _): SourceRect) {
    let bar = (x, y, width, HEADER);
    if let Some(delta) = dragged(ui, frame, "chat.popup.title", bar) {
        let place = model.chat_window.popup.fitted(frame.plane.ui_scale());
        frame
            .events
            .push(UiEvent::ChatPopupPlace(place.moved(delta, frame.plane.ui_scale())));
    }
    let title = (x + 14.0, y + 8.0, 100.0, 16.0);
    glass::text(
        ui,
        frame,
        title,
        (WindowId::Chat.title(), 14.0, theme::GOLD_TITLE),
        Align2::LEFT_CENTER,
    );
    let note = (x + 14.0, y + 24.0, width - 14.0 - 206.0, 13.0);
    let kept = xlqy_core::tr!("只保存在这台设备上");
    glass::text(ui, frame, note, (kept, 9.5, theme::LABEL_2), Align2::LEFT_CENTER);
    let line = frame.rect(x + 12.0, y + HEADER - 1.0, width - 24.0, 0.0);
    ui.painter()
        .line_segment([line.left_top(), line.right_top()], (0.85, theme::SEPARATOR));

    input::draw_search(ui, frame, model, (x + width - 200.0, y + 12.0, 132.0, 20.0));
    let size = model.chat_window.text_size().to_string();
    let place = Place {
        parent: PARENT,
        id: "chat.popup.text-size",
        src: (x + width - 62.0, y + 12.0, 24.0, 20.0),
    };
    glass::capsule_button(
        ui,
        frame,
        place,
        (&size, "chat.popup.text-size", glass::Capsule::Neutral),
        true,
        UiEvent::ChatNextTextSize,
    );
    let place = Place {
        parent: PARENT,
        id: "chat.popup.close",
        src: (x + width - 32.0, y + 11.0, 22.0, 22.0),
    };
    glass::close_button(ui, frame, place, UiEvent::CloseWindow(WindowId::Chat));
}

fn draw_grip(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, model: &UiModel, (x, y, width, height): SourceRect) {
    let source = (x + width - 15.0, y + height - 15.0, 14.0, 14.0);
    if let Some(delta) = dragged(ui, frame, "chat.popup.grip", source) {
        let place = model.chat_window.popup.fitted(frame.plane.ui_scale());
        frame
            .events
            .push(UiEvent::ChatPopupPlace(place.resized(delta, frame.plane.ui_scale())));
    }
    for step in [4.0, 7.0, 10.0] {
        let corner = frame.rect(x + width - 4.0 - step, y + height - 4.0 - step, step, step);
        ui.painter()
            .line_segment([corner.left_bottom(), corner.right_top()], (1.0, theme::GOLD_TITLE));
    }
}

/// How far the pointer dragged `source` since the last frame, in pixels of
/// the 800x600 screen.
fn dragged(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, id: &str, source: SourceRect) -> Option<(f32, f32)> {
    let area = frame.rect(source.0, source.1, source.2, source.3);
    let response = ui.interact(area, egui::Id::new(id), egui::Sense::drag());
    frame.record(id, PARENT, UiNodeKind::Button, source, Vec::new(), Some("typed_drag_event"));
    let delta = response.drag_delta() / frame.plane.base().scale;
    (response.dragged() && delta != egui::Vec2::ZERO).then_some((delta.x, delta.y))
}

/// Notches of the mouse wheel over `area`, upwards positive.
fn wheel(ui: &egui::Ui, area: egui::Rect) -> f32 {
    let turned = crate::screen_ui::hud::chat::wheel(ui, area);
    if turned == 0.0 {
        0.0
    } else {
        turned.signum()
    }
}

/// The first of the rows shown by a list of `count` rows, moved by the wheel.
fn list_offset(ui: &egui::Ui, id: &str, area: egui::Rect, count: usize, shown: usize) -> usize {
    let id = egui::Id::new(id);
    let last = count.saturating_sub(shown);
    let offset = ui.data(|data| data.get_temp::<usize>(id)).unwrap_or(0).min(last);
    let offset = match wheel(ui, area) {
        turned if turned > 0.0 => offset.saturating_sub(1),
        turned if turned < 0.0 => (offset + 1).min(last),
        _ => offset,
    };
    ui.data_mut(|data| data.insert_temp(id, offset));
    offset
}

/// The talk with one person; what is typed next goes to him.
fn talk_to(frame: &mut ScreenFrame<'_>, name: &str) {
    frame.events.push(UiEvent::ChatFocus(ChatFocus::Popup));
    frame.events.push(UiEvent::ChatPartner(Some(name.to_owned())));
}
