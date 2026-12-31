//! The lists that stand on the input line: the names after an "@" and the
//! ready phrases. They look like the list of sent lines.
use bevy_egui::egui;
use xlqy_core::chat_window::{mention_choices, phrases};
use xlqy_testkit::UiNodeKind;

use super::super::{HudFrame, BOTTOM_Y};
use crate::ui::{self, UiEvent};

const ROW: f32 = 14.0;
const LEFT: f32 = 182.0;

pub(super) fn draw_mentions(ui: &mut egui::Ui, frame: &mut HudFrame<'_>, world: &ui::WorldSnapshot, model: &ui::UiModel) {
    // The popup offers them at its own line.
    let in_popup = model.chat_focus == ui::ChatFocus::Popup;
    if in_popup || model.chat_history_menu.is_some() || model.chat_window.phrases_open {
        return;
    }
    let names = mention_choices(model, world);
    if let Some(chosen) = draw_list(ui, frame, "hud.chat.mention", &names).chosen {
        frame.events.push(UiEvent::ChatMention(names[chosen].clone()));
    }
}

pub(super) fn draw_phrases(ui: &mut egui::Ui, frame: &mut HudFrame<'_>) {
    let phrases = phrases().map(str::to_owned);
    let list = draw_list(ui, frame, "hud.chat.phrase", &phrases);
    if let Some(chosen) = list.chosen {
        frame.events.push(UiEvent::ChatInsertText(phrases[chosen].clone()));
    }
    if list.chosen.is_some() || list.clicked_beside {
        frame.events.push(UiEvent::ChatPhraseMenu);
    }
}

#[derive(Default)]
struct List {
    chosen: Option<usize>,
    clicked_beside: bool,
}

fn draw_list(ui: &mut egui::Ui, frame: &mut HudFrame<'_>, id: &str, entries: &[String]) -> List {
    if entries.is_empty() {
        return List::default();
    }
    let height = entries.len() as f32 * ROW;
    let source = (LEFT, BOTTOM_Y + 40.0 - height, 130.0, height);
    let panel = frame.rect(source.0, source.1, source.2, source.3);
    frame.interactive_rects.push(panel);
    ui.painter().rect_filled(panel, 0.0, egui::Color32::from_rgba_unmultiplied(0, 0, 0, 220));
    frame.record(id, "hud.chat", UiNodeKind::Panel, source, Vec::new(), Some("typed_ui_event"));
    let mut chosen = None;
    for (index, value) in entries.iter().enumerate() {
        let row = (source.0, source.1 + index as f32 * ROW, source.2, ROW);
        let rect = frame.rect(row.0, row.1, row.2, row.3);
        let semantic = format!("{id}.{index}");
        let response = frame.interact(ui, &semantic, rect);
        let color = if response.hovered() { egui::Color32::YELLOW } else { egui::Color32::GREEN };
        ui.painter().with_clip_rect(rect).text(
            rect.left_center() + egui::vec2(2.0 * frame.plane.scale, 0.0),
            egui::Align2::LEFT_CENTER,
            value,
            crate::screen_ui::fonts::source(frame.plane.scale),
            color,
        );
        if response.clicked() {
            chosen = Some(index);
        }
        frame.record(semantic, id, UiNodeKind::Button, row, Vec::new(), Some("typed_ui_event"));
    }
    let clicked_beside = ui.input(|input| {
        input.pointer.any_click() && input.pointer.latest_pos().is_some_and(|at| !panel.contains(at))
    });
    List { chosen, clicked_beside }
}
