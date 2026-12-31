use super::*;
use crate::system_settings::SystemSettingsEvent;
use crate::{UiEvent, UiModel};

#[test]
fn hud_chat_place_defaults_match_original_layout() {
    let place = HudChatPlace::default();
    assert_eq!(place.x, 0.0);
    assert_eq!(place.bottom, 535.0);
    assert_eq!(place.width, 480.0);
    assert_eq!(place.chat_rows, 7);
    assert_eq!(place.system_top(6), 451.0);
    assert_eq!(place.chat_bottom(6), 450.0);
    assert_eq!(place.chat_top(6), 352.0);
    assert_eq!(place.right_edge(), 491.0);
}

#[test]
fn hud_chat_place_clamps_width_rows_and_position_strictly_inside_free_rect() {
    let huge = HudChatPlace {
        x: 999.0,
        bottom: 999.0,
        width: 1200.0,
        chat_rows: 40,
    }
    .clamped(6);
    assert_eq!(huge.width, HudChatPlace::MAX_WIDTH);
    assert_eq!(huge.chat_rows, HudChatPlace::MAX_CHAT_ROWS);
    assert!(huge.x >= 0.0 && huge.right_edge() <= 800.0);
    assert!(huge.bottom <= 535.0);
    assert!(huge.chat_top(6) - hud_place::TOP_CHROME >= 18.0);

    let tiny = HudChatPlace {
        x: -100.0,
        bottom: -50.0,
        width: 50.0,
        chat_rows: 0,
    }
    .clamped(6);
    assert_eq!(tiny.width, HudChatPlace::MIN_WIDTH);
    assert_eq!(tiny.chat_rows, HudChatPlace::MIN_CHAT_ROWS);
    assert_eq!(tiny.x, 0.0);
    assert!(tiny.chat_top(6) - hud_place::TOP_CHROME >= 18.0);
    assert!(tiny.bottom <= 535.0);
}

#[test]
fn resizing_right_and_top_edges_keeps_opposite_anchors_fixed() {
    let base = HudChatPlace {
        x: 120.0,
        bottom: 500.0,
        width: 400.0,
        chat_rows: 7,
    };

    let wider = base.resized_width(900.0, 6, 1.0);
    assert_eq!(wider.x, 120.0);
    assert_eq!(wider.right_edge(), 800.0);

    let narrower = base.resized_width(-900.0, 6, 1.0);
    assert_eq!(narrower.x, 120.0);
    assert_eq!(narrower.width, HudChatPlace::MIN_WIDTH);

    let taller = base.with_chat_rows(12, 6, 1.0);
    assert_eq!(taller.x, 120.0);
    assert_eq!(taller.bottom, 500.0);
    assert_eq!(taller.chat_rows, 12);

    let corner = base.resized_top_right(50.0, 10, 6, 1.0);
    assert_eq!(corner.x, 120.0);
    assert_eq!(corner.bottom, 500.0);
    assert_eq!(corner.width, 450.0);
    assert_eq!(corner.chat_rows, 10);
}

#[test]
fn hud_chat_place_persists_in_choices_and_is_backwards_compatible() {
    let mut model = UiModel::default();
    let custom = HudChatPlace {
        x: 84.0,
        bottom: 510.0,
        width: 360.0,
        chat_rows: 11,
    };
    crate::reduce(&mut model, UiEvent::HudChatPlace(custom));

    let encoded = encode_choices(&model);
    assert!(encoded.contains("hud_chat=84,510,360,11\n"), "{encoded}");

    let mut restored = UiModel::default();
    restore_choices(&mut restored, &encoded);
    assert_eq!(restored.chat_window.hud_place, custom);

    // Older saved preferences without `hud_chat=` keep the default placement.
    let mut legacy = UiModel::default();
    restore_choices(&mut legacy, "text=12\nrows=6\npopup=60,60,520,360\n");
    assert_eq!(legacy.chat_window.hud_place, HudChatPlace::default());

    // Malformed `hud_chat=` lines are ignored safely.
    let mut bad = UiModel::default();
    restore_choices(&mut bad, "hud_chat=not,a,place\n");
    assert_eq!(bad.chat_window.hud_place, HudChatPlace::default());
}

#[test]
fn reset_defaults_restores_hud_chat_place_to_default() {
    let mut model = UiModel::default();
    crate::reduce(
        &mut model,
        UiEvent::HudChatPlace(HudChatPlace {
            x: 100.0,
            bottom: 480.0,
            width: 320.0,
            chat_rows: 12,
        }),
    );
    assert_ne!(model.chat_window.hud_place, HudChatPlace::default());

    crate::reduce(
        &mut model,
        UiEvent::SystemSettings(SystemSettingsEvent::ResetDefaults),
    );
    assert_eq!(model.chat_window.hud_place, HudChatPlace::default());
}
