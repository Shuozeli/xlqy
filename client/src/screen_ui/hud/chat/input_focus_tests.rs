use crate::screen_ui::{frame::ScreenFrame, root::SourcePlane};
use bevy_egui::egui;
use xlqy_core::{ChatFocus, UiEvent, UiModel};

fn frame(context: &egui::Context, model: &UiModel, input: Vec<egui::Event>) -> Vec<UiEvent> {
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let mut events = Vec::new();
    let _ = context.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            events: input,
            ..Default::default()
        },
        |_| {
            let mut rects = Vec::new();
            let mut trace = Default::default();
            let mut frame = ScreenFrame::new(
                SourcePlane::from_viewport(bounds),
                &mut rects,
                &mut events,
                &mut trace,
            );
            super::input::draw_inputs(context, &mut frame, model);
        },
    );
    events
}

fn pointer(pos: egui::Pos2) -> Vec<egui::Event> {
    vec![
        egui::Event::PointerMoved(pos),
        egui::Event::PointerButton {
            pos,
            pressed: true,
            button: egui::PointerButton::Primary,
            modifiers: Default::default(),
        },
    ]
}

#[test]
fn outside_press_releases_either_chat_editor_and_does_not_reclaim_focus() {
    for focus in [ChatFocus::Draft, ChatFocus::Target] {
        // Arrange: typed draft and recipient must survive focus changes.
        let context = egui::Context::default();
        let mut model = UiModel::default();
        model.chat_focus = focus;
        model.chat_draft = "未发送内容".into();
        model.chat_target = "测试好友".into();
        frame(&context, &model, vec![]);
        frame(&context, &model, vec![]);
        assert!(context.memory(|m| m.focused().is_some()));
        // Act: the actual egui input adapter receives a world-space mouse press.
        let events = frame(&context, &model, pointer(egui::pos2(700.0, 150.0)));
        // Assert: release is a typed UI event, never a chat send or lost draft.
        assert!(matches!(
            events.as_slice(),
            [UiEvent::ChatFocus(ChatFocus::None)]
        ));
        for event in events {
            xlqy_core::reduce(&mut model, event);
        }
        frame(&context, &model, vec![]);
        assert_eq!(context.memory(|m| m.focused()), None);
        assert_eq!(model.chat_focus, ChatFocus::None);
        assert_eq!(model.chat_draft, "未发送内容");
        assert_eq!(model.chat_target, "测试好友");
    }
}

#[test]
fn pressing_inside_current_editor_keeps_its_keyboard_capture() {
    for (focus, pos) in [
        (ChatFocus::Draft, egui::pos2(250.0, 585.0)),
        (ChatFocus::Target, egui::pos2(140.0, 585.0)),
    ] {
        // Arrange
        let context = egui::Context::default();
        let mut model = UiModel::default();
        model.chat_focus = focus;
        frame(&context, &model, vec![]);
        frame(&context, &model, vec![]);
        // Act
        let events = frame(&context, &model, pointer(pos));
        // Assert
        assert!(!events
            .iter()
            .any(|e| matches!(e, UiEvent::ChatFocus(ChatFocus::None))));
        assert!(context.memory(|m| m.focused().is_some()));
    }
}

#[test]
fn hover_outside_without_press_cannot_steal_chat_focus() {
    // Arrange
    let context = egui::Context::default();
    let mut model = UiModel::default();
    model.chat_focus = ChatFocus::Draft;
    frame(&context, &model, vec![]);
    frame(&context, &model, vec![]);
    // Act
    let events = frame(
        &context,
        &model,
        vec![egui::Event::PointerMoved(egui::pos2(700.0, 150.0))],
    );
    // Assert
    assert!(!events
        .iter()
        .any(|e| matches!(e, UiEvent::ChatFocus(ChatFocus::None))));
    assert!(context.memory(|m| m.focused().is_some()));
}

#[test]
fn focused_text_edit_does_not_duplicate_raw_enter_actions() {
    // Arrange: the game-render keyboard boundary owns Enter because egui can
    // consume it before this screen pass observes the focused editor.
    let context = egui::Context::default();
    let mut model = UiModel::default();
    model.chat_focus = ChatFocus::Draft;
    model.chat_draft = "普通聊天".into();
    model.system_options[xlqy_core::SystemOption::SingleLineChat.index()] = true;
    frame(&context, &model, vec![]);
    frame(&context, &model, vec![]);
    let enter = egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: Some(egui::Key::Enter),
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    };

    // Act: egui receives the same physical key, after the raw adapter has
    // already converted it into the authoritative typed UI event.
    let events = frame(&context, &model, vec![enter]);

    // Assert: this renderer must not submit or change typed focus a second
    // time. The raw adapter's state-machine test covers the actual action.
    assert!(!events
        .iter()
        .any(|event| matches!(event, UiEvent::ChatSubmit(_) | UiEvent::ChatFocus(_))));
}

#[test]
fn released_typed_chat_focus_also_releases_the_egui_keyboard_capture() {
    for focus in [ChatFocus::Draft, ChatFocus::Target] {
        // Arrange: the editor owns egui focus, then a reducer (single-line
        // Enter, Escape owner, ...) releases the typed HUD focus.
        let context = egui::Context::default();
        let mut model = UiModel::default();
        model.chat_focus = focus;
        frame(&context, &model, vec![]);
        frame(&context, &model, vec![]);
        assert!(context.egui_wants_keyboard_input());
        model.chat_focus = ChatFocus::None;

        // Act
        let events = frame(&context, &model, vec![]);

        // Assert: game hotkeys are no longer suppressed by a stale editor.
        assert!(events.is_empty());
        assert_eq!(context.memory(|m| m.focused()), None);
        assert!(!context.egui_wants_keyboard_input());
    }
}

#[test]
fn clicking_an_idle_chat_editor_keeps_the_focus_it_just_gained() {
    // Arrange
    let context = egui::Context::default();
    let mut model = UiModel::default();
    let pos = egui::pos2(250.0, 592.0);
    frame(&context, &model, vec![]);
    frame(&context, &model, vec![egui::Event::PointerMoved(pos)]);

    // Act: in this frame the typed ChatFocus event has not reached the
    // reducer yet, so the model still says None.
    let events = frame(&context, &model, pointer(pos));

    // Assert
    assert!(events
        .iter()
        .any(|e| matches!(e, UiEvent::ChatFocus(ChatFocus::Draft))));
    assert!(context.memory(|m| m.focused().is_some()));
    for event in events {
        xlqy_core::reduce(&mut model, event);
    }
    frame(&context, &model, vec![]);
    assert!(context.egui_wants_keyboard_input());
}

#[test]
fn typing_after_choosing_a_name_goes_behind_the_name() {
    // Arrange: "@" typed by hand, the cursor behind it.
    let context = egui::Context::default();
    context.set_fonts(crate::screen_ui::fonts::definitions());
    let mut model = UiModel::default();
    model.chat_focus = ChatFocus::Draft;
    frame(&context, &model, vec![]);
    for event in frame(&context, &model, vec![egui::Event::Text("@".into())]) {
        xlqy_core::reduce(&mut model, event);
    }
    xlqy_core::reduce(&mut model, UiEvent::ChatMention("青萝".into()));
    frame(&context, &model, vec![]);

    // Act
    for event in frame(&context, &model, vec![egui::Event::Text("等我".into())]) {
        xlqy_core::reduce(&mut model, event);
    }

    // Assert
    assert_eq!(model.chat_draft, "@青萝 等我");
}
