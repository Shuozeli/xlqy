use bevy::input::ButtonInput;
use bevy::prelude::KeyCode;

use crate::ui;

/// KmUiEditBox.cpp OnKeyDown VK_UP/VK_DOWN (`ListUp`/`ListDown`): a focused
/// HUD chat editor recalls its own history. Egui's single-line editor would
/// otherwise consume both keys as caret moves, so the raw-key adapter owns
/// them while typed chat focus is set, like Tab and Enter.
pub(super) fn history_recall(
    keys: &ButtonInput<KeyCode>,
    focus: ui::ChatFocus,
) -> Option<ui::UiEvent> {
    let kind = match focus {
        ui::ChatFocus::Draft | ui::ChatFocus::Popup => ui::ChatHistoryKind::Draft,
        ui::ChatFocus::Target => ui::ChatHistoryKind::Target,
        ui::ChatFocus::None => return None,
    };
    let older = if keys.just_pressed(KeyCode::ArrowUp) {
        true
    } else if keys.just_pressed(KeyCode::ArrowDown) {
        false
    } else {
        return None;
    };
    Some(ui::UiEvent::ChatHistoryRecall { kind, older })
}
