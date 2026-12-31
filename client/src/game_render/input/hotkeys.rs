use bevy::input::ButtonInput;
use bevy::prelude::KeyCode;

use crate::ui;

/// The original assistant has a Cancel=True close button in its topmost tool
/// window. It owns Escape even while one of its text fields has focus.
pub(super) fn assistant_cancel(keys: &ButtonInput<KeyCode>, open: bool) -> Option<ui::UiEvent> {
    (open && keys.just_pressed(KeyCode::Escape))
        .then_some(ui::UiEvent::CloseWindow(ui::WindowId::Assistant))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HotkeyIntent {
    QuickItem(u32),
    QuickSkill(u32),
    ToggleWindow(ui::WindowId),
    OpenWindow(ui::WindowId),
    TogglePopup(ui::HudPopup),
    ToggleOption(ui::SystemOption),
    ChatChannel(ui::ChatChannel),
    /// Source Alt+7: re-open the system message channel.
    ChatSystemChannel,
    Mount,
    Rest,
    /// GameMain.cpp VK_SPACE -> AutoPickItem (not a generic interact).
    PickUpGround,
    OpenCashShop,
    ToggleAssistantRunning,
    /// Source `X` (GameMain.cpp:454-459): toggle `m_AlwaysRun`.
    ToggleAlwaysRun,
    ResizeMinimap(i8),
    Escape,
}

pub(super) fn intents(keys: &ButtonInput<KeyCode>) -> Vec<HotkeyIntent> {
    let mut intents = Vec::new();
    let control = modifier(keys, KeyCode::ControlLeft, KeyCode::ControlRight);
    let alt = modifier(keys, KeyCode::AltLeft, KeyCode::AltRight);

    if alt {
        for (index, key) in DIGITS.iter().enumerate().take(6) {
            if keys.just_pressed(*key) {
                intents.push(HotkeyIntent::ChatChannel(CHAT_CHANNELS[index]));
            }
        }
        if keys.just_pressed(KeyCode::Digit7) {
            intents.push(HotkeyIntent::ChatSystemChannel);
        }
    } else {
        for (index, key) in DIGITS.iter().enumerate().take(5) {
            if keys.just_pressed(*key) {
                intents.push(HotkeyIntent::QuickItem(index as u32));
            }
        }
    }

    for (index, key) in FUNCTION_KEYS.iter().enumerate() {
        if keys.just_pressed(*key) {
            intents.push(HotkeyIntent::QuickSkill(index as u32));
        }
    }

    for (key, window) in WINDOW_KEYS {
        if keys.just_pressed(key) {
            intents.push(HotkeyIntent::ToggleWindow(window));
        }
    }

    if keys.just_pressed(KeyCode::KeyK) {
        intents.push(if control {
            HotkeyIntent::ToggleAssistantRunning
        } else {
            HotkeyIntent::OpenWindow(ui::WindowId::Assistant)
        });
    }
    for (key, popup) in [
        (KeyCode::KeyH, ui::HudPopup::Help),
        (KeyCode::KeyM, ui::HudPopup::WorldMap),
    ] {
        if keys.just_pressed(key) {
            intents.push(HotkeyIntent::TogglePopup(popup));
        }
    }
    for (key, option) in [
        (KeyCode::KeyC, ui::SystemOption::MinimapNpcs),
        (KeyCode::Tab, ui::SystemOption::MinimapVisible),
    ] {
        if keys.just_pressed(key) {
            intents.push(HotkeyIntent::ToggleOption(option));
        }
    }
    for (key, intent) in [
        (KeyCode::KeyQ, HotkeyIntent::Mount),
        (KeyCode::KeyZ, HotkeyIntent::Rest),
        (KeyCode::KeyX, HotkeyIntent::ToggleAlwaysRun),
        (KeyCode::Space, HotkeyIntent::PickUpGround),
        (KeyCode::KeyG, HotkeyIntent::OpenCashShop),
        (KeyCode::Minus, HotkeyIntent::ResizeMinimap(-1)),
        (KeyCode::NumpadSubtract, HotkeyIntent::ResizeMinimap(-1)),
        (KeyCode::Equal, HotkeyIntent::ResizeMinimap(1)),
        (KeyCode::NumpadAdd, HotkeyIntent::ResizeMinimap(1)),
        (KeyCode::Backquote, HotkeyIntent::ResizeMinimap(1)),
        (KeyCode::Escape, HotkeyIntent::Escape),
    ] {
        if keys.just_pressed(key) {
            intents.push(intent);
        }
    }
    intents
}

/// A modifier counts as held for this frame's key presses when it is down or
/// was released this frame: a fast chord (Ctrl down, K down, K up, Ctrl up)
/// can arrive inside one browser frame, and Bevy then reports K as
/// `just_pressed` while Control is already only `just_released`.
fn modifier(keys: &ButtonInput<KeyCode>, left: KeyCode, right: KeyCode) -> bool {
    keys.any_pressed([left, right]) || keys.any_just_released([left, right])
}

const DIGITS: [KeyCode; 6] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
];

const CHAT_CHANNELS: [ui::ChatChannel; 6] = [
    ui::ChatChannel::World,
    ui::ChatChannel::Map,
    ui::ChatChannel::Near,
    ui::ChatChannel::Team,
    ui::ChatChannel::Guild,
    ui::ChatChannel::Private,
];

const FUNCTION_KEYS: [KeyCode; 10] = [
    KeyCode::F1,
    KeyCode::F2,
    KeyCode::F3,
    KeyCode::F4,
    KeyCode::F5,
    KeyCode::F6,
    KeyCode::F7,
    KeyCode::F8,
    KeyCode::F9,
    KeyCode::F10,
];

/// Source GameMain.cpp window keys, plus `J` (unused by the source) for the
/// server-kept 日志 window.
const WINDOW_KEYS: [(KeyCode, ui::WindowId); 16] = [
    (KeyCode::KeyA, ui::WindowId::Character),
    (KeyCode::KeyE, ui::WindowId::Inventory),
    (KeyCode::KeyR, ui::WindowId::Trade),
    (KeyCode::KeyS, ui::WindowId::Skill),
    (KeyCode::KeyT, ui::WindowId::Task),
    (KeyCode::KeyN, ui::WindowId::NpcSearch),
    (KeyCode::KeyY, ui::WindowId::TaskQuery),
    (KeyCode::KeyW, ui::WindowId::Nearby),
    (KeyCode::KeyB, ui::WindowId::VendingSeller),
    (KeyCode::KeyD, ui::WindowId::Team),
    (KeyCode::KeyO, ui::WindowId::System),
    (KeyCode::KeyF, ui::WindowId::Friend),
    (KeyCode::KeyL, ui::WindowId::LifeSkill),
    (KeyCode::KeyP, ui::WindowId::Guild),
    (KeyCode::KeyJ, ui::WindowId::PlayerLog),
    (KeyCode::KeyV, ui::WindowId::Chat),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn pressed(keys: impl IntoIterator<Item = KeyCode>) -> ButtonInput<KeyCode> {
        let mut input = ButtonInput::default();
        for key in keys {
            input.press(key);
        }
        input
    }

    #[test]
    fn assistant_cancel_only_claims_escape_when_the_tool_window_is_open() {
        for (open, key, closes) in [
            (true, KeyCode::Escape, true),
            (false, KeyCode::Escape, false),
            (true, KeyCode::KeyK, false),
        ] {
            // Arrange
            let keys = pressed([key]);
            // Act
            let event = assistant_cancel(&keys, open);
            // Assert
            assert_eq!(
                matches!(
                    event,
                    Some(ui::UiEvent::CloseWindow(ui::WindowId::Assistant))
                ),
                closes
            );
        }
    }

    #[test]
    fn source_action_keys_have_direct_semantics() {
        // Arrange
        let cases = [
            (KeyCode::KeyZ, HotkeyIntent::Rest),
            (KeyCode::KeyX, HotkeyIntent::ToggleAlwaysRun),
            (KeyCode::Space, HotkeyIntent::PickUpGround),
            (KeyCode::KeyQ, HotkeyIntent::Mount),
            (
                KeyCode::KeyM,
                HotkeyIntent::TogglePopup(ui::HudPopup::WorldMap),
            ),
            (
                KeyCode::KeyB,
                HotkeyIntent::ToggleWindow(ui::WindowId::VendingSeller),
            ),
            (
                KeyCode::KeyY,
                HotkeyIntent::ToggleWindow(ui::WindowId::TaskQuery),
            ),
            (
                KeyCode::KeyJ,
                HotkeyIntent::ToggleWindow(ui::WindowId::PlayerLog),
            ),
        ];

        // Act + Assert
        for (key, expected) in cases {
            assert_eq!(intents(&pressed([key])), vec![expected]);
        }
    }

    #[test]
    fn k_and_control_k_have_distinct_source_behaviour() {
        // Arrange
        let plain = pressed([KeyCode::KeyK]);
        let control = pressed([KeyCode::ControlLeft, KeyCode::KeyK]);

        // Act
        let plain_intents = intents(&plain);
        let control_intents = intents(&control);

        // Assert
        assert_eq!(
            plain_intents,
            vec![HotkeyIntent::OpenWindow(ui::WindowId::Assistant)]
        );
        assert_eq!(control_intents, vec![HotkeyIntent::ToggleAssistantRunning]);
    }

    /// Press and release every key in order inside one frame.
    fn tapped_in_one_frame(keys: &[KeyCode]) -> ButtonInput<KeyCode> {
        let mut input = ButtonInput::default();
        for key in keys {
            input.press(*key);
        }
        for key in keys.iter().rev() {
            input.release(*key);
        }
        input
    }

    #[test]
    fn a_chord_pressed_and_released_inside_one_frame_keeps_its_modifier() {
        // Arrange: the browser delivered Ctrl+K and Alt+3 as whole chords
        // within one frame, so Control/Alt are only just_released.
        let control_k = tapped_in_one_frame(&[KeyCode::ControlLeft, KeyCode::KeyK]);
        let alt_3 = tapped_in_one_frame(&[KeyCode::AltLeft, KeyCode::Digit3]);

        // Act
        let toggled = intents(&control_k);
        let channel = intents(&alt_3);

        // Assert
        assert_eq!(toggled, vec![HotkeyIntent::ToggleAssistantRunning]);
        assert_eq!(channel, vec![HotkeyIntent::ChatChannel(CHAT_CHANNELS[2])]);
    }

    #[test]
    fn alt_digits_select_channels_without_using_items() {
        // Arrange
        let channels = CHAT_CHANNELS;

        // Act
        let actual = DIGITS.map(|key| intents(&pressed([KeyCode::AltLeft, key])));

        // Assert
        for (index, actual) in actual.into_iter().enumerate() {
            assert_eq!(actual, vec![HotkeyIntent::ChatChannel(channels[index])]);
        }
    }

    #[test]
    fn visible_quick_bars_map_to_five_items_and_ten_skills() {
        // Arrange
        let item_keys = DIGITS[..5].to_vec();
        let skill_keys = FUNCTION_KEYS;

        // Act
        let items = item_keys
            .into_iter()
            .map(|key| intents(&pressed([key])))
            .collect::<Vec<_>>();
        let skills = skill_keys.map(|key| intents(&pressed([key])));

        // Assert
        assert_eq!(items.len(), 5);
        for (index, actual) in items.into_iter().enumerate() {
            assert_eq!(actual, vec![HotkeyIntent::QuickItem(index as u32)]);
        }
        for (index, actual) in skills.into_iter().enumerate() {
            assert_eq!(actual, vec![HotkeyIntent::QuickSkill(index as u32)]);
        }
    }
}
