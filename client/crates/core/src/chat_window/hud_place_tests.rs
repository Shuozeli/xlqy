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

#[test]
fn left_edge_keeps_right_fixed_even_at_limits_and_enlarged_scale() {
    for scale in [1.0, 1.5, 2.0] {
        let base = HudChatPlace { x: 130.0, ..HudChatPlace::default() }.fitted(6, scale);
        for dx in [-900.0, -13.0, 19.0, 900.0] {
            let result = base.resized_left(dx, 6, scale);
            assert_eq!(result, result.fitted(6, scale));
            assert!((result.right_edge() - base.right_edge()).abs() < 0.01);
            assert_eq!(result.bottom, base.bottom);
        }
    }
}

#[test]
fn side_panel_and_compact_choices_preserve_the_old_layout_across_restarts() {
    let mut model = UiModel::default();
    restore_choices(&mut model, "hud_chat=90,490,430,9\nrows=8\n");
    let original = model.chat_window.hud_place;
    crate::reduce(&mut model, UiEvent::SideChatOpen(true));
    assert_eq!(model.chat_window.active_hud_place(), HudChatPlace::compact());
    assert_eq!(model.chat_window.hud_rows(), 3);
    let edited = HudChatPlace::compact().resized_left(30.0, 3, 1.0);
    crate::reduce(&mut model, UiEvent::HudChatPlace(edited));
    crate::reduce(&mut model, UiEvent::SystemBoxRows(5));
    crate::reduce(&mut model, UiEvent::HudChatFold(true));
    let mut restored = UiModel::default();
    restore_choices(&mut restored, &encode_choices(&model));
    assert!(!restored.chat_window.side_open());
    assert!(!restored.chat_window.hud_folded());
    assert_eq!(restored.chat_window.active_hud_place(), original);
    assert_eq!(restored.chat_window.hud_rows(), 8);
    crate::reduce(&mut restored, UiEvent::SideChatOpen(true));
    assert!(restored.chat_window.hud_folded());
    assert_eq!(restored.chat_window.active_hud_place(), edited);
    assert_eq!(restored.chat_window.hud_rows(), 5);
    crate::reduce(&mut restored, UiEvent::HudChatCompact(false));
    assert_eq!(restored.chat_window.active_hud_place(), original);
    crate::reduce(&mut restored, UiEvent::SystemSettings(SystemSettingsEvent::ResetDefaults));
    assert!(restored.chat_window.side_open());
    assert!(restored.chat_window.hud_compact());
    assert!(!restored.chat_window.hud_folded());
    assert_eq!(restored.chat_window.active_hud_place(), HudChatPlace::compact());
}

#[test]
fn hidden_system_log_leaves_no_gap_after_drag_or_reload() {
    for compact in [false, true] {
        let mut model = UiModel::default();
        model.system_options[crate::SystemOption::SystemLog.index()] = false;
        crate::reduce(&mut model, UiEvent::HudChatCompact(compact));
        let moved = model.chat_window.active_hud_place().moved((0.0, -800.0), 0, 1.0);
        crate::reduce(&mut model, UiEvent::HudChatPlace(moved));
        assert_eq!(model.chat_window.active_hud_place(), moved);
        let mut restored = UiModel::default();
        restore_choices(&mut restored, &encode_choices(&model));
        let place = restored.chat_window.active_hud_place();
        assert_eq!(place.chat_top(0) - hud_place::TOP_CHROME, hud_place::FREE.1);
        let rows = restored.chat_window.hud_rows();
        assert!(rows > 0);
        assert_eq!(place.fitted(rows, 1.0).chat_top(rows) - hud_place::TOP_CHROME, hud_place::FREE.1);
    }
}
