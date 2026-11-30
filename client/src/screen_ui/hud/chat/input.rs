use bevy_egui::egui;

use crate::ui;

use super::super::HudFrame;
use super::BOTTOM_Y;

pub fn draw_inputs(context: &egui::Context, frame: &mut HudFrame<'_>, model: &ui::UiModel) {
    // Snapshot the Alt-channel intent before either TextEdit can consume it.
    // Tab and Enter are owned by the raw Bevy keyboard adapter because egui
    // consumes navigation/submission keys before this screen pass can observe
    // every focused-editor state consistently.
    let alt_channels = context.input(|input| {
        let alt_channels = if input.modifiers.alt {
            [
                egui::Key::Num1,
                egui::Key::Num2,
                egui::Key::Num3,
                egui::Key::Num4,
                egui::Key::Num5,
                egui::Key::Num6,
                egui::Key::Num7,
            ]
            .into_iter()
            .position(|key| input.key_pressed(key))
        } else {
            None
        };
        alt_channels
    });
    let focus_before_inputs = context.memory(|memory| memory.focused());
    let target_response = chat_input_area(
        context,
        frame,
        "hud.chat.target",
        (116.0, BOTTOM_Y + 43.0, 60.0, 15.0),
        &model.chat_target,
        true,
    );
    let draft_response = chat_input_area(
        context,
        frame,
        "hud.chat.input",
        (183.0, BOTTOM_Y + 43.0, 320.0, 15.0),
        &model.chat_draft,
        false,
    );

    if target_response.secondary_clicked() {
        frame
            .events
            .push(ui::UiEvent::ChatHistoryMenu(ui::ChatHistoryKind::Target));
    }
    if draft_response.secondary_clicked() {
        frame
            .events
            .push(ui::UiEvent::ChatHistoryMenu(ui::ChatHistoryKind::Draft));
    }

    // Original KmUiEditBox::OnMouseDown clears focus when the click was
    // consumed elsewhere or is outside the editor. Do not let stale UI focus
    // reclaim it before the queued ChatFocus event reaches the reducer.
    let outside_press = context.input(|input| input.pointer.any_pressed())
        && !target_response.contains_pointer()
        && !draft_response.contains_pointer();
    if outside_press {
        context.memory_mut(|memory| {
            memory.surrender_focus(target_response.id);
            memory.surrender_focus(draft_response.id);
        });
        if model.chat_focus != ui::ChatFocus::None {
            frame
                .events
                .push(ui::UiEvent::ChatFocus(ui::ChatFocus::None));
        }
    }
    // KmUiEditBox swallows keys only while m_Focused. Once the typed HUD
    // focus has been released (single-line Enter, Whisper/history reducers,
    // any ChatFocus(None)), egui must not keep a stale editor focus: that
    // would leave `wants_keyboard_input` set and block every game hotkey
    // until the player happened to click the map. A click that has just
    // focused an editor is still waiting for its ChatFocus event.
    let stale_editor_focus = model.chat_focus == ui::ChatFocus::None
        && ((target_response.has_focus() && !target_response.gained_focus())
            || (draft_response.has_focus() && !draft_response.gained_focus()));
    if stale_editor_focus {
        context.memory_mut(|memory| {
            memory.surrender_focus(target_response.id);
            memory.surrender_focus(draft_response.id);
        });
    }
    // Root draws HUD before the other windows. Their focused editors must see
    // Alt themselves, even when the typed HUD focus is one frame old.
    // Retain entry focus too: a single-line editor can release it on Enter.
    let owns_other = |focus: Option<egui::Id>| {
        focus.is_some_and(|id| id != target_response.id && id != draft_response.id)
    };
    if owns_other(context.memory(|memory| memory.focused()))
        || (owns_other(focus_before_inputs)
            && !target_response.has_focus()
            && !draft_response.has_focus())
    {
        return;
    }
    if !outside_press && context.memory(|memory| memory.focused().is_none()) {
        match model.chat_focus {
            ui::ChatFocus::Draft => draft_response.request_focus(),
            ui::ChatFocus::Target => target_response.request_focus(),
            ui::ChatFocus::None => {}
        }
    }

    if let Some(index) = alt_channels {
        // Status.cpp OnKeyDown: Alt+1..Alt+7 call SetChannel(0..6); index 6
        // is the system log.
        let event = [
            ui::ChatChannel::World,
            ui::ChatChannel::Map,
            ui::ChatChannel::Near,
            ui::ChatChannel::Team,
            ui::ChatChannel::Guild,
            ui::ChatChannel::Private,
        ]
        .get(index)
        .map_or(ui::UiEvent::ChatSystemChannel, |channel| {
            ui::UiEvent::ChatChannel(*channel)
        });
        frame.events.push(event);
    }
    if draft_response.gained_focus() {
        frame
            .events
            .push(ui::UiEvent::ChatFocus(ui::ChatFocus::Draft));
    } else if target_response.gained_focus() {
        frame
            .events
            .push(ui::UiEvent::ChatFocus(ui::ChatFocus::Target));
    }
}

fn chat_input_area(
    context: &egui::Context,
    frame: &mut HudFrame<'_>,
    id: &str,
    source: (f32, f32, f32, f32),
    current: &str,
    target: bool,
) -> egui::Response {
    let physical = frame.rect(source.0, source.1, source.2, source.3);
    frame.interactive_rects.push(physical);
    let inner = egui::Area::new(format!("xlqy.screen.{id}").into())
        .order(egui::Order::Foreground)
        .interactable(true)
        .fixed_pos(physical.min)
        .show(context, |ui| {
            ui.set_min_size(physical.size());
            ui.set_max_size(physical.size());
            let maximum = if target {
                ui::CHAT_TARGET_MAX_BYTES
            } else {
                ui::CHAT_DRAFT_MAX_BYTES
            };
            let mut value = limit_source_bytes(current, maximum);
            let response = ui.add_sized(
                physical.size(),
                egui::TextEdit::singleline(&mut value)
                    .id_source(id)
                    .frame(egui::Frame::NONE)
                    .font(crate::screen_ui::fonts::source(frame.plane.scale))
                    .text_color(egui::Color32::WHITE),
            );
            if response.changed() {
                value = limit_source_bytes(&value, maximum);
                frame.events.push(if target {
                    ui::UiEvent::ChatTargetChanged(value.clone())
                } else {
                    ui::UiEvent::ChatDraftChanged(value.clone())
                });
            }
            response
        });
    inner.inner
}

/// Source edit boxes count GBK bytes: CJK characters cost two, ASCII one.
fn limit_source_bytes(value: &str, maximum: usize) -> String {
    xlqy_core::truncate_source_bytes(value, maximum).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chat_inputs_enforce_source_gbk_byte_limits_without_splitting_unicode() {
        // Arrange
        let target = "甲".repeat(20);
        let draft = "仙".repeat(80);

        // Act
        let target = limit_source_bytes(&target, ui::CHAT_TARGET_MAX_BYTES);
        let draft = limit_source_bytes(&draft, ui::CHAT_DRAFT_MAX_BYTES);

        // Assert
        assert_eq!(target.chars().count(), 9);
        assert_eq!(draft.chars().count(), 39);
    }

    #[test]
    fn ascii_chat_input_keeps_the_full_byte_limit() {
        // Arrange
        let draft = "a".repeat(100);

        // Act
        let draft = limit_source_bytes(&draft, ui::CHAT_DRAFT_MAX_BYTES);

        // Assert
        assert_eq!(draft.len(), 78);
    }
}
