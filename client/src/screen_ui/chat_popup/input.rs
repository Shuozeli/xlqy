//! What can be typed: the line to send with its channel, and the search.
use bevy_egui::egui::{self, Align2, CornerRadius};
use xlqy_core::chat_window::{mention_choices, ChatTab};
use xlqy_core::{ChatChannel, ChatFocus, UiEvent, UiModel, WorldSnapshot};
use xlqy_testkit::UiNodeKind;

use super::PARENT;
use crate::screen_ui::activity_hub::theme;
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, SourceRect};
use crate::screen_ui::hud::chat::cursor_after_insertion;

const CHANNELS: [ChatChannel; 6] = [
    ChatChannel::World,
    ChatChannel::Map,
    ChatChannel::Near,
    ChatChannel::Team,
    ChatChannel::Guild,
    ChatChannel::Private,
];
const LIST_ROW: f32 = 18.0;

pub(super) fn draw(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, world: &WorldSnapshot, model: &UiModel, source: SourceRect) {
    let (x, y, width, height) = source;
    let send = 46.0;
    let channel = 82.0_f32.min(width * 0.35);
    draw_channel(ui, frame, model, (x, y, channel, height));
    let line = (x + channel + 4.0, y, width - channel - send - 8.0, height);
    draw_line(ui, frame, model, line);
    if button(
        ui,
        frame,
        "chat.popup.send",
        (x + width - send, y, send, height),
        xlqy_core::tr!("发送"),
        true,
    ) {
        frame.events.push(UiEvent::ChatFocus(ChatFocus::Popup));
        frame.events.push(UiEvent::ChatSubmit(model.chat_draft.clone()));
    }
    if model.chat_focus != ChatFocus::Popup {
        return;
    }
    let names = mention_choices(model, world);
    if !names.is_empty() {
        if let Some(chosen) = list_above(ui, frame, "chat.popup.mention", (line.0, y, 150.0), &names) {
            frame.events.push(UiEvent::ChatMention(names[chosen].clone()));
        }
    } else if let Some(refusal) = &model.chat_send.refusal {
        let place = (line.0, y - 17.0, line.2, 15.0);
        let area = frame.rect(place.0, place.1, place.2, place.3);
        ui.painter().rect_filled(area, 3.0, theme::ISLAND_BG);
        glass::text(
            ui,
            frame,
            (place.0 + 6.0, place.1, place.2 - 8.0, place.3),
            (refusal, 10.0, theme::IOS_ORANGE),
            Align2::LEFT_CENTER,
        );
        let paint = vec![glass::text_trace(refusal, "chat.popup.refusal", 10.0, theme::IOS_ORANGE)];
        frame.record("chat.popup.refusal", PARENT, UiNodeKind::Text, place, paint, None);
    }
}

fn channel_label(model: &UiModel, channel: ChatChannel) -> String {
    let tab = ChatTab::ALL.into_iter().find(|tab| tab.send_channel() == Some(channel));
    let label = tab.map_or("", ChatTab::label);
    if channel == ChatChannel::Private && !model.chat_target.trim().is_empty() {
        format!("{label} {}", model.chat_target.trim())
    } else {
        label.to_owned()
    }
}

/// Where the line goes; a click offers the other channels.
fn draw_channel(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, model: &UiModel, source: SourceRect) {
    let opened = egui::Id::new("chat.popup.channel.open");
    let mut open = ui.data(|data| data.get_temp::<bool>(opened)).unwrap_or(false);
    let label = channel_label(model, model.chat_channel);
    let pressed_before = open;
    if button(ui, frame, "chat.popup.channel", source, &label, false) {
        open = !open;
    }
    if pressed_before && open {
        let labels = CHANNELS.map(|channel| channel_label(model, channel));
        if let Some(chosen) = list_above(ui, frame, "chat.popup.channel.choice", (source.0, source.1, 100.0), &labels) {
            frame.events.push(UiEvent::ChatChannel(CHANNELS[chosen]));
            open = false;
        } else if ui.input(|input| input.pointer.any_click()) {
            open = false;
        }
    }
    ui.data_mut(|data| data.insert_temp(opened, open));
}

/// A list standing on `(x, bottom, width)`; the row that was clicked.
fn list_above(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    (x, bottom, width): (f32, f32, f32),
    labels: &[String],
) -> Option<usize> {
    let height = labels.len() as f32 * LIST_ROW + 6.0;
    let panel = (x, bottom - 3.0 - height, width, height);
    let area = frame.rect(panel.0, panel.1, panel.2, panel.3);
    frame.claim_surface(ui, id, area);
    ui.painter()
        .rect_filled(area, CornerRadius::same((6.0 * frame.plane.scale) as u8), theme::ISLAND_BG);
    ui.painter().rect_stroke(
        area,
        CornerRadius::same((6.0 * frame.plane.scale) as u8),
        (1.0, theme::GLASS_EDGE),
        egui::StrokeKind::Inside,
    );
    let mut chosen = None;
    for (index, label) in labels.iter().enumerate() {
        let row = (panel.0 + 3.0, panel.1 + 3.0 + index as f32 * LIST_ROW, panel.2 - 6.0, LIST_ROW);
        let rect = frame.rect(row.0, row.1, row.2, row.3);
        let id = format!("{id}.{index}");
        let response = frame.interact(ui, &id, rect);
        if response.hovered() {
            ui.painter().rect_filled(rect, 3.0, theme::HUD_GLASS_HOVER);
        }
        glass::text(
            ui,
            frame,
            (row.0 + 6.0, row.1, row.2 - 8.0, row.3),
            (label, 10.5, theme::LABEL),
            Align2::LEFT_CENTER,
        );
        if response.clicked() {
            chosen = Some(index);
        }
        let paint = vec![glass::text_trace(label, "chat.popup.choice", 10.5, theme::LABEL)];
        frame.record(id, PARENT, UiNodeKind::Button, row, paint, Some("typed_ui_event"));
    }
    chosen
}

/// The line being written, the same one as on the bottom bar.
fn draw_line(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, model: &UiModel, source: SourceRect) {
    let mut value = xlqy_core::truncate_source_bytes(&model.chat_draft, crate::ui::CHAT_DRAFT_MAX_BYTES).to_owned();
    let hint = xlqy_core::tr!("在这里说话…");
    let response = editor(ui, frame, "chat.popup.input", source, &mut value, hint);
    cursor_after_insertion(ui.ctx(), response.id, model);
    if response.changed() {
        let value = xlqy_core::truncate_source_bytes(&value, crate::ui::CHAT_DRAFT_MAX_BYTES).to_owned();
        frame.events.push(UiEvent::ChatDraftChanged(value));
    }
    let writing = model.chat_focus == ChatFocus::Popup;
    if response.gained_focus() && !writing {
        frame.events.push(UiEvent::ChatFocus(ChatFocus::Popup));
    } else if response.has_focus() && !writing {
        ui.memory_mut(|memory| memory.surrender_focus(response.id));
    }
    if !writing {
        return;
    }
    // A press on the popup's tabs or lines goes on writing, one beside it does not.
    let pressed_beside = ui.input(|input| {
        input.pointer.any_pressed()
            && input
                .pointer
                .interact_pos()
                .is_some_and(|at| !super::covers(frame.plane.base(), model, at))
    });
    if pressed_beside {
        ui.memory_mut(|memory| memory.surrender_focus(response.id));
        frame.events.push(UiEvent::ChatFocus(ChatFocus::None));
    } else if ui.memory(|memory| memory.focused().is_none()) {
        response.request_focus();
    }
}

pub(super) fn draw_search(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, model: &UiModel, source: SourceRect) {
    let mut words = model.chat_window.search.clone();
    let response = editor(ui, frame, "chat.popup.search", source, &mut words, xlqy_core::tr!("搜索"));
    if response.gained_focus() && model.chat_focus != ChatFocus::None {
        frame.events.push(UiEvent::ChatFocus(ChatFocus::None));
    }
    if response.changed() {
        frame.events.push(UiEvent::ChatSearch(words));
    }
    if !model.chat_window.search.is_empty() {
        let clear = (source.0 + source.2 - 17.0, source.1 + 3.0, 14.0, 14.0);
        let area = frame.rect(clear.0, clear.1, clear.2, clear.3);
        let clicked = frame.interact(ui, "chat.popup.search.clear", area).clicked();
        theme::paint_close_x(ui.painter(), area.center(), 3.0 * frame.plane.scale, theme::LABEL_2);
        frame.record(
            "chat.popup.search.clear",
            PARENT,
            UiNodeKind::Button,
            clear,
            Vec::new(),
            Some("typed_ui_event"),
        );
        if clicked {
            frame.events.push(UiEvent::ChatSearch(String::new()));
        }
    }
}

fn editor(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, id: &str, source: SourceRect, value: &mut String, hint: &str) -> egui::Response {
    let s = frame.plane.scale;
    let well = frame.rect(source.0, source.1, source.2, source.3);
    ui.painter().rect_filled(well, CornerRadius::same((6.0 * s) as u8), theme::WELL_BG);
    ui.painter().rect_stroke(
        well,
        CornerRadius::same((6.0 * s) as u8),
        (0.85, theme::CARD_EDGE),
        egui::StrokeKind::Inside,
    );
    frame.interactive_rects.push(well);
    let inside = well.shrink2(egui::vec2(7.0 * s, 2.0 * s));
    let edit = egui::TextEdit::singleline(value)
        .id(egui::Id::new(id))
        .font(glass::font(frame, 11.0))
        .text_color(theme::LABEL)
        .frame(egui::Frame::NONE)
        .vertical_align(egui::Align::Center)
        .hint_text(egui::RichText::new(hint).color(theme::LABEL_3))
        .desired_width(inside.width());
    let response = ui.put(inside, edit);
    let paint = vec![glass::text_trace(value, id, 11.0, theme::LABEL)];
    frame.record(id, PARENT, UiNodeKind::Container, source, paint, Some("text_input"));
    response
}

/// A capsule; whether it was clicked.
pub(super) fn button(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, id: &str, source: SourceRect, label: &str, primary: bool) -> bool {
    let s = frame.plane.scale;
    let rect = frame.rect(source.0, source.1, source.2, source.3);
    let response = frame.interact(ui, id, rect);
    let (fill, ink) = match (primary, response.hovered()) {
        (true, _) => (theme::CTA_BG, theme::CTA_TEXT),
        (false, false) => (theme::PILL_NEUTRAL, theme::LABEL),
        (false, true) => (theme::HUD_GLASS_ACTIVE, theme::LABEL),
    };
    glass::paint_capsule(ui.painter(), rect, source.3 * 0.5 * s, fill);
    glass::text(
        ui,
        frame,
        (source.0 + 6.0, source.1, source.2 - 12.0, source.3),
        (label, 10.0, ink),
        Align2::CENTER_CENTER,
    );
    let paint = vec![glass::text_trace(label, "chat.popup.button", 10.0, ink)];
    frame.record(id, PARENT, UiNodeKind::Button, source, paint, Some("typed_ui_event"));
    response.clicked()
}
