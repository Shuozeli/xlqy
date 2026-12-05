//! Production `keyboard_actions` checks for the source KmGame::OnKeyDown
//! rules: minimap wrap and chat history recall.
use super::*;
use crate::QueuedAction;

fn app(captured: bool, keys: &[KeyCode]) -> App {
    let mut app = App::new();
    app.init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ScreenInputCapture>()
        .init_resource::<ui::UiRes>()
        .init_resource::<Actions>()
        .init_resource::<Walker>()
        .init_resource::<HeldRun>()
        .add_systems(Update, keyboard_actions);
    app.world_mut()
        .resource_mut::<ScreenInputCapture>()
        .keyboard = captured;
    app.world_mut().resource_mut::<Walker>().have_pos = true;
    for key in keys {
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(*key);
    }
    app
}

fn stand_count(app: &App) -> usize {
    app.world()
        .resource::<Actions>()
        .0
        .iter()
        .filter(|action| matches!(action, QueuedAction::AppearanceAction(0)))
        .count()
}

#[test]
fn every_minimap_key_wraps_like_the_top_bar_button() {
    for (key, expected) in [
        (KeyCode::NumpadSubtract, 2),
        (KeyCode::Minus, 2),
        (KeyCode::NumpadAdd, 1),
        (KeyCode::Equal, 1),
        (KeyCode::Backquote, 1),
    ] {
        // Arrange: start at the smallest size.
        let mut app = app(false, &[key]);

        // Act
        app.update();

        // Assert
        assert_eq!(
            app.world().resource::<ui::UiRes>().0.minimap_state,
            expected
        );
    }
}

#[test]
fn plus_at_the_largest_minimap_size_wraps_to_the_smallest() {
    // Arrange
    let mut app = app(false, &[KeyCode::NumpadAdd]);
    app.world_mut().resource_mut::<ui::UiRes>().0.minimap_state = 2;

    // Act
    app.update();

    // Assert
    assert_eq!(app.world().resource::<ui::UiRes>().0.minimap_state, 0);
}

#[test]
fn page_keys_are_not_bound() {
    for key in [KeyCode::PageUp, KeyCode::PageDown] {
        // Arrange: facing source direction 0.
        let mut app = app(false, &[key]);
        app.world_mut().resource_mut::<Walker>().facing = crate::source_direction_vector(0);

        // Act
        app.update();

        // Assert: the facing is unchanged and no Stand is sent.
        let facing = app.world().resource::<Walker>().facing;
        assert_eq!(
            xlqy_core::source_direction_from_vector(facing.x, facing.y),
            0
        );
        assert_eq!(stand_count(&app), 0);
    }
}

#[test]
fn up_and_down_in_a_focused_chat_editor_recall_history() {
    for (key, expected) in [(KeyCode::ArrowUp, "最新"), (KeyCode::ArrowDown, "最早")] {
        // Arrange: egui owns the keyboard while the draft editor is focused.
        let mut app = app(true, &[key]);
        {
            let mut model = app.world_mut().resource_mut::<ui::UiRes>();
            model.0.chat_focus = ui::ChatFocus::Draft;
            model.0.chat_draft_history = vec!["最新".into(), "中间".into(), "最早".into()];
        }

        // Act
        app.update();

        // Assert
        let model = &app.world().resource::<ui::UiRes>().0;
        assert_eq!(model.chat_draft, expected);
        assert!(app.world().resource::<Actions>().0.is_empty());
    }
}

#[test]
fn arrow_keys_without_chat_focus_do_not_touch_chat_history() {
    // Arrange
    let mut app = app(false, &[KeyCode::ArrowUp]);
    app.world_mut()
        .resource_mut::<ui::UiRes>()
        .0
        .chat_draft_history = vec!["旧话".into()];

    // Act
    app.update();

    // Assert
    assert_eq!(app.world().resource::<ui::UiRes>().0.chat_draft, "");
}

#[test]
fn released_chat_focus_lets_global_hotkeys_through_again() {
    // Arrange: after single-line Enter the HUD focus is None and the screen
    // pass no longer reports keyboard capture.
    let mut app = app(false, &[KeyCode::KeyE]);
    app.world_mut().resource_mut::<ui::UiRes>().0.chat_focus = ui::ChatFocus::None;

    // Act
    app.update();

    // Assert
    assert!(app
        .world()
        .resource::<ui::UiRes>()
        .0
        .is_open(ui::WindowId::Inventory));
}

/// Gameplay keys outside the game world (here Z, 坐下) queue nothing: the
/// connection is not in the world, so the server would not take the
/// command. In the game the same key still works.
#[test]
fn gameplay_keys_wait_for_the_game_world() {
    for in_game in [false, true] {
        // Arrange
        let mut app = app(false, &[KeyCode::KeyZ]);
        app.insert_resource(GameplayKeys(in_game));

        // Act
        app.update();

        // Assert
        let queued = !app.world().resource::<Actions>().0.is_empty();
        assert_eq!(queued, in_game);
    }
}
