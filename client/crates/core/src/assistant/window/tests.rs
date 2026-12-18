use super::*;
use crate::{reduce, UiEvent, UiModel, WindowId};

#[test]
fn movement_is_ui_owned_bounded_and_retained_across_close() {
    // Arrange
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::OpenWindow(WindowId::Assistant));
    // Act
    let effects = reduce(
        &mut model,
        UiEvent::AssistantWindow(WindowEvent::MoveTo { x: -500, y: 999 }),
    );
    // Assert
    assert!(effects.is_empty());
    assert_eq!(model.assistant.window.position, [3, 231]);
    // Arrange: close and reopen don't reset the moved native-style tool window.
    reduce(&mut model, UiEvent::CloseWindow(WindowId::Assistant));
    // Act
    reduce(&mut model, UiEvent::OpenWindow(WindowId::Assistant));
    // Assert
    assert_eq!(model.assistant.window.position, [3, 231]);
}

#[test]
fn newly_opened_game_windows_remain_below_the_assistant() {
    for window in [WindowId::TopTen, WindowId::Guild, WindowId::Shop] {
        // Arrange
        let mut model = UiModel::default();
        reduce(&mut model, UiEvent::OpenWindow(WindowId::Assistant));
        // Act
        reduce(&mut model, UiEvent::OpenWindow(window));
        // Assert
        assert!(model.is_open(window));
        assert_eq!(model.z_order, [window, WindowId::Assistant]);
    }
}

#[test]
fn apply_closes_only_after_matching_success_and_never_after_reopen() {
    for (reply, close_first, should_close) in
        [(7, false, true), (8, false, false), (7, true, false)]
    {
        // Arrange
        let mut model = UiModel::default();
        reduce(&mut model, UiEvent::OpenWindow(WindowId::Assistant));
        reduce(
            &mut model,
            UiEvent::AssistantWindow(WindowEvent::Applying(7)),
        );
        if close_first {
            reduce(&mut model, UiEvent::CloseWindow(WindowId::Assistant));
            reduce(&mut model, UiEvent::OpenWindow(WindowId::Assistant));
        }
        // Act
        reduce(
            &mut model,
            UiEvent::AssistantWindow(WindowEvent::Applied {
                request_id: reply,
                success: true,
            }),
        );
        // Assert
        assert_eq!(model.is_open(WindowId::Assistant), !should_close);
    }
}

#[test]
fn failed_apply_does_not_hide_unsaved_settings() {
    // Arrange
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::OpenWindow(WindowId::Assistant));
    reduce(
        &mut model,
        UiEvent::AssistantWindow(WindowEvent::Applying(7)),
    );
    // Act
    reduce(
        &mut model,
        UiEvent::AssistantWindow(WindowEvent::Applied {
            request_id: 7,
            success: false,
        }),
    );
    // Assert
    assert!(model.is_open(WindowId::Assistant));
    assert_eq!(model.assistant.window.pending_apply, None);
}

#[test]
fn session_reset_cancels_apply_without_resetting_window_position() {
    // Arrange
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::OpenWindow(WindowId::Assistant));
    reduce(
        &mut model,
        UiEvent::AssistantWindow(WindowEvent::MoveTo { x: 100, y: 100 }),
    );
    reduce(
        &mut model,
        UiEvent::AssistantWindow(WindowEvent::Applying(7)),
    );
    // Act
    reduce(
        &mut model,
        UiEvent::AssistantWindow(WindowEvent::CancelPending),
    );
    // Assert
    assert_eq!(model.assistant.window.pending_apply, None);
    assert_eq!(model.assistant.window.position, [100, 100]);
    assert!(model.is_open(WindowId::Assistant));
}

#[test]
fn late_success_after_session_reset_cannot_close_the_window() {
    // Arrange
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::OpenWindow(WindowId::Assistant));
    reduce(
        &mut model,
        UiEvent::AssistantWindow(WindowEvent::Applying(7)),
    );
    reduce(
        &mut model,
        UiEvent::AssistantWindow(WindowEvent::CancelPending),
    );
    // Act
    reduce(
        &mut model,
        UiEvent::AssistantWindow(WindowEvent::Applied {
            request_id: 7,
            success: true,
        }),
    );
    // Assert
    assert!(model.is_open(WindowId::Assistant));
}

#[test]
fn imported_file_only_drafts_source_life_display_until_apply() {
    // Arrange: start from the display switched off.
    let mut model = UiModel::default();
    model.assistant.config.show_life = false;

    // Act
    reduce(
        &mut model,
        UiEvent::AssistantWindow(WindowEvent::ImportedFile { show_life: true }),
    );

    // Assert
    assert!(!model.assistant.config.show_life);
    assert!(crate::assistant::project_assistant(&model.assistant).show_life);

    // Act: the source Apply button commits this local display flag.
    reduce(&mut model, UiEvent::OpenWindow(WindowId::Assistant));
    reduce(
        &mut model,
        UiEvent::AssistantWindow(WindowEvent::Applying(7)),
    );

    // Assert
    assert!(model.assistant.config.show_life);
}

#[test]
fn closing_and_reopening_discards_unapplied_draft_and_triggers_server_sync() {
    // Arrange
    let mut model = UiModel::default();
    model.assistant.config.show_life = false;
    let opened = reduce(&mut model, UiEvent::OpenWindow(WindowId::Assistant));
    assert_eq!(
        opened,
        vec![crate::ServerAction::AssistantWindow(WindowCommand::Sync)]
    );
    reduce(
        &mut model,
        UiEvent::AssistantSetting(crate::AssistantSetting::ShowLife),
    );
    assert!(crate::assistant::project_assistant(&model.assistant).show_life);

    // Act: close without Apply, then reopen via ToggleWindow.
    reduce(&mut model, UiEvent::CloseWindow(WindowId::Assistant));
    let reopened = reduce(&mut model, UiEvent::ToggleWindow(WindowId::Assistant));

    // Assert: unapplied local draft is discarded and reopening pulls fresh server state.
    assert_eq!(
        reopened,
        vec![crate::ServerAction::AssistantWindow(WindowCommand::Sync)]
    );
    assert!(!crate::assistant::project_assistant(&model.assistant).show_life);
    assert!(!model.assistant.config.show_life);
}

#[test]
fn reloading_settings_discards_unapplied_life_checkbox_draft() {
    // Arrange
    let mut model = UiModel::default();
    model.assistant.config.show_life = false;
    reduce(&mut model, UiEvent::OpenWindow(WindowId::Assistant));
    reduce(
        &mut model,
        UiEvent::AssistantSetting(crate::AssistantSetting::ShowLife),
    );
    assert!(crate::assistant::project_assistant(&model.assistant).show_life);

    // Act
    let actions = reduce(
        &mut model,
        UiEvent::AssistantWindow(WindowEvent::Command(WindowCommand::Reload)),
    );

    // Assert
    assert_eq!(
        actions,
        vec![crate::ServerAction::AssistantWindow(WindowCommand::Reload)]
    );
    assert!(!model.assistant.config.show_life);
    assert!(!crate::assistant::project_assistant(&model.assistant).show_life);
}

#[test]
fn session_life_display_restores_the_stored_flag_like_source_init() {
    // Arrange: the in-memory default is ON; this character stored OFF.
    let mut model = UiModel::default();
    model.assistant.window.show_life_draft = Some(true);

    // Act
    reduce(
        &mut model,
        UiEvent::AssistantWindow(WindowEvent::SessionLifeDisplay(false)),
    );

    // Assert
    assert!(!model.assistant.config.show_life);
    assert_eq!(model.assistant.window.show_life_draft, None);
    assert!(!crate::assistant::project_assistant(&model.assistant).show_life);
}

#[test]
fn at_seventy_percent_the_window_can_be_dragged_to_every_plane_edge() {
    // Arrange: 界面缩放 70%; the window is placed about its own centre, so
    // its position range widens by the space the smaller window frees.
    let mut model = UiModel::default();
    model.settings.ui_scale = crate::system_settings::UiScale::Seventy;
    reduce(&mut model, UiEvent::OpenWindow(WindowId::Assistant));

    // Act
    reduce(
        &mut model,
        UiEvent::AssistantWindow(WindowEvent::MoveTo { x: -500, y: -500 }),
    );
    let top_left = model.assistant.window.position;
    reduce(
        &mut model,
        UiEvent::AssistantWindow(WindowEvent::MoveTo { x: 999, y: 999 }),
    );
    let bottom_right = model.assistant.window.position;

    // Assert: the drawn 304.5x268.8 window (title included) reaches 3/4 from
    // the plane's top-left and 797/597 at the bottom-right, as at 100%.
    let drawn_left = top_left[0] as f32 + 435.0 * 0.15;
    let drawn_top = top_left[1] as f32 - 18.0 + 384.0 * 0.15;
    let drawn_right = bottom_right[0] as f32 + 435.0 * 0.85;
    let drawn_bottom = bottom_right[1] as f32 - 18.0 + 384.0 * 0.85;
    assert!((3.0..4.0).contains(&drawn_left), "{top_left:?}");
    assert!((4.0..5.0).contains(&drawn_top), "{top_left:?}");
    assert!((796.0..=797.0).contains(&drawn_right), "{bottom_right:?}");
    assert!((596.0..=597.0).contains(&drawn_bottom), "{bottom_right:?}");
}
