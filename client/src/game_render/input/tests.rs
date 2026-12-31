use super::*;
use crate::QueuedAction;

fn app(open: bool, captured: bool, keys: &[KeyCode]) -> App {
    let mut app = App::new();
    app.init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ScreenInputCapture>()
        .init_resource::<ui::UiRes>()
        .init_resource::<Actions>()
        .init_resource::<Walker>()
        .add_systems(Update, keyboard_actions);
    app.world_mut()
        .resource_mut::<ScreenInputCapture>()
        .keyboard = captured;
    if open {
        ui::reduce(
            &mut app.world_mut().resource_mut::<ui::UiRes>().0,
            ui::UiEvent::OpenWindow(ui::WindowId::Assistant),
        );
    }
    for key in keys {
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(*key);
    }
    app
}

#[test]
fn plain_k_shows_assistant_without_closing_an_existing_window_or_losing_draft() {
    for open in [false, true] {
        // Arrange
        let mut app = app(open, false, &[KeyCode::KeyK]);
        {
            let mut model = app.world_mut().resource_mut::<ui::UiRes>();
            model.0.assistant.window.position = [100, 90];
            model.0.assistant.window.pending_apply = Some(19);
        }
        // Act: actual production keyboard system, not a manually selected reducer event.
        app.update();
        // Assert
        let model = &app.world().resource::<ui::UiRes>().0;
        assert!(model.is_open(ui::WindowId::Assistant));
        assert_eq!(model.assistant.window.position, [100, 90]);
        assert_eq!(model.assistant.window.pending_apply, Some(19));
        assert!(!model.assistant.runtime.running);
        assert!(app.world().resource::<Actions>().0.is_empty());
    }
}

#[test]
fn focused_screen_editor_suppresses_plain_k_and_control_k() {
    for open in [false, true] {
        for keys in [
            vec![KeyCode::KeyK],
            vec![KeyCode::ControlLeft, KeyCode::KeyK],
        ] {
            // Arrange
            let mut app = app(open, true, &keys);
            // Act
            app.update();
            // Assert
            let model = &app.world().resource::<ui::UiRes>().0;
            assert_eq!(model.is_open(ui::WindowId::Assistant), open);
            assert!(!model.assistant.runtime.running);
            assert!(app.world().resource::<Actions>().0.is_empty());
        }
    }
}

#[test]
fn captured_tab_cycles_both_hud_chat_editors_without_reaching_global_hotkeys() {
    for (before, after) in [
        (ui::ChatFocus::Draft, ui::ChatFocus::Target),
        (ui::ChatFocus::Target, ui::ChatFocus::Draft),
    ] {
        // Arrange
        let mut app = app(false, true, &[KeyCode::Tab]);
        app.world_mut().resource_mut::<ui::UiRes>().0.chat_focus = before;
        let minimap_before = app.world().resource::<ui::UiRes>().0.system_options
            [ui::SystemOption::MinimapVisible.index()];

        // Act
        app.update();

        // Assert
        let model = &app.world().resource::<ui::UiRes>().0;
        assert_eq!(model.chat_focus, after);
        assert_eq!(
            model.system_options[ui::SystemOption::MinimapVisible.index()],
            minimap_before
        );
        assert!(app.world().resource::<Actions>().0.is_empty());
    }
}

#[test]
fn enter_opens_returns_submits_and_respects_other_focused_editors() {
    for (focus, captured, expected_focus, expected_actions) in [
        (ui::ChatFocus::None, false, ui::ChatFocus::Draft, 0),
        (ui::ChatFocus::Target, true, ui::ChatFocus::Draft, 0),
        (ui::ChatFocus::Draft, true, ui::ChatFocus::None, 1),
        (ui::ChatFocus::Popup, true, ui::ChatFocus::Popup, 1),
        (ui::ChatFocus::None, true, ui::ChatFocus::None, 0),
    ] {
        // Arrange
        let mut app = app(false, captured, &[KeyCode::Enter]);
        {
            let mut model = app.world_mut().resource_mut::<ui::UiRes>();
            model.0.chat_focus = focus;
            model.0.chat_draft = "真实回车发送".into();
            model.0.system_options[ui::SystemOption::SingleLineChat.index()] = true;
        }

        // Act
        app.update();

        // Assert
        let model = &app.world().resource::<ui::UiRes>().0;
        assert_eq!(model.chat_focus, expected_focus);
        assert_eq!(app.world().resource::<Actions>().0.len(), expected_actions);
        assert_eq!(model.chat_draft.is_empty(), expected_actions == 1);
    }
}

fn open_quantity_prompt(app: &mut App) {
    let mut model = app.world_mut().resource_mut::<ui::UiRes>();
    model.0.modal = Some(ui::Modal::ShopQuantityInput {
        owner: ui::ModalOwner::Shop,
        prompt: "输入购买数量：".into(),
        shop_id: "cash/藏珍阁/宝石".into(),
        npc_id: String::new(),
        item_name: "金刚石".into(),
    });
    model.0.modal_draft = "12".into();
}

#[test]
fn escape_cancels_a_focused_input_box_instead_of_being_swallowed() {
    // Arrange: the focused edit box captures the keyboard.
    let mut app = app(false, true, &[KeyCode::Escape]);
    open_quantity_prompt(&mut app);

    // Act
    app.update();

    // Assert
    let model = &app.world().resource::<ui::UiRes>().0;
    assert!(model.modal.is_none());
    assert!(model.modal_draft.is_empty());
    assert!(model.hud_popup.is_none(), "Escape must not also open the exit popup");
    assert!(app.world().resource::<Actions>().0.is_empty());
}

#[test]
fn enter_in_an_input_box_never_reaches_the_chat_editors() {
    for (focus, captured) in [(ui::ChatFocus::None, false), (ui::ChatFocus::Draft, true)] {
        // Arrange
        let mut app = app(false, captured, &[KeyCode::Enter]);
        open_quantity_prompt(&mut app);
        {
            let mut model = app.world_mut().resource_mut::<ui::UiRes>();
            model.0.chat_focus = focus;
            model.0.chat_draft = "不应发送".into();
        }

        // Act
        app.update();

        // Assert: the box's own editor submits on the egui pass.
        let model = &app.world().resource::<ui::UiRes>().0;
        assert_eq!(model.chat_focus, focus);
        assert_eq!(model.chat_draft, "不应发送");
        assert!(model.modal.is_some());
        assert!(app.world().resource::<Actions>().0.is_empty());
    }
}

#[test]
fn escape_cancels_a_purchase_prompt_before_closing_the_open_assistant() {
    // Arrange: a shop opened from 物品助手 leaves the assistant open, and the
    // focused quantity box captures the keyboard.
    let mut app = app(true, true, &[KeyCode::Escape]);
    open_quantity_prompt(&mut app);

    // Act
    app.update();

    // Assert: the modal box owns Escape (KmInputBox::ShowModal); the
    // assistant stays, so a second Escape is needed to close it.
    let model = &app.world().resource::<ui::UiRes>().0;
    assert!(model.modal.is_none());
    assert!(model.modal_draft.is_empty());
    assert!(model.is_open(ui::WindowId::Assistant));
    assert!(app.world().resource::<Actions>().0.is_empty());
}

#[test]
fn assistant_escape_closes_even_with_editor_focus_without_stopping_helper() {
    // Arrange
    let mut app = app(true, true, &[KeyCode::Escape]);
    app.world_mut()
        .resource_mut::<ui::UiRes>()
        .0
        .assistant
        .toggle_running();
    // Act
    app.update();
    // Assert
    let model = &app.world().resource::<ui::UiRes>().0;
    assert!(!model.is_open(ui::WindowId::Assistant));
    assert!(model.assistant.runtime.running);
    assert!(app.world().resource::<Actions>().0.is_empty());
}

#[test]
fn f1_uses_the_production_keyboard_system_to_queue_quick_skill_zero() {
    // Arrange
    let mut app = app(false, false, &[KeyCode::F1]);

    // Act
    app.update();

    // Assert
    assert_eq!(app.world().resource::<ui::UiRes>().0.current_quick_skill, 0);
    assert!(matches!(
        app.world().resource::<Actions>().0.as_slice(),
        [QueuedAction::Routed(action, argument, 0)]
            if action == "quickskill" && argument.is_empty()
    ));
}

#[test]
fn e_and_t_open_the_inventory_and_task_windows_from_real_hotkeys() {
    for (key, window) in [
        (KeyCode::KeyE, ui::WindowId::Inventory),
        (KeyCode::KeyT, ui::WindowId::Task),
    ] {
        // Arrange
        let mut app = app(false, false, &[key]);

        // Act
        app.update();

        // Assert
        assert!(app.world().resource::<ui::UiRes>().0.is_open(window));
        assert!(app.world().resource::<Actions>().0.is_empty());
    }
}

#[test]
fn escape_closes_open_windows_while_a_hud_chat_editor_has_focus() {
    // Arrange: KmUiEditBox::OnKeyDown (blade2 KmUiEditBox.cpp:223) never
    // consumes VK_ESCAPE, so the focused chat editor still lets
    // KmGame::OnKeyDown reach ShowExit -> CloseAllWindow.
    for focus in [ui::ChatFocus::Draft, ui::ChatFocus::Target] {
        let mut app = app(false, true, &[KeyCode::Escape]);
        {
            let mut model = app.world_mut().resource_mut::<ui::UiRes>();
            model.0.chat_focus = focus;
            ui::reduce(&mut model.0, ui::UiEvent::OpenWindow(ui::WindowId::Inventory));
        }

        // Act
        app.update();

        // Assert
        let model = &app.world().resource::<ui::UiRes>().0;
        assert!(!model.is_open(ui::WindowId::Inventory));
        assert!(model.hud_popup.is_none());
    }
}

#[test]
fn escape_closes_v3_modals_one_by_one_without_opening_exit_popup() {
    let mut app = app(false, true, &[KeyCode::Escape]);
    let mut rt = crate::screen_ui::root::ScreenUiRuntime::default();
    rt.v3_hud.equip_filter_open = true;
    rt.v3_hud.map_guide_open = true;
    rt.v3_hud.titles_open = true;
    app.insert_resource(rt);

    // Press 1 -> closes equip_filter_open only, Exit popup stays closed.
    app.update();
    {
        let rt = app.world().resource::<crate::screen_ui::root::ScreenUiRuntime>();
        assert!(!rt.v3_hud.equip_filter_open);
        assert!(rt.v3_hud.map_guide_open);
        assert!(rt.v3_hud.titles_open);
        assert!(app.world().resource::<ui::UiRes>().0.hud_popup.is_none());
    }

    // Press 2 -> closes map_guide_open.
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Escape);
    app.update();
    {
        let rt = app.world().resource::<crate::screen_ui::root::ScreenUiRuntime>();
        assert!(!rt.v3_hud.map_guide_open);
        assert!(rt.v3_hud.titles_open);
        assert!(app.world().resource::<ui::UiRes>().0.hud_popup.is_none());
    }

    // Press 3 -> closes titles_open; still does NOT open Exit popup.
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Escape);
    app.update();
    {
        let rt = app.world().resource::<crate::screen_ui::root::ScreenUiRuntime>();
        assert!(!rt.v3_hud.any_modal_open());
        assert!(app.world().resource::<ui::UiRes>().0.hud_popup.is_none());
    }
}
