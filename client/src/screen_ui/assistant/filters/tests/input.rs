use super::fixture::{key, Fixture};
use bevy_egui::egui;
use xlqy_core::{
    assistant::filters::{Command, Edit, Kind},
    ChatFocus, UiEvent,
};

#[test]
fn real_pointer_and_enter_keep_each_memo_focus_with_hud_present() {
    for kind in Kind::ALL {
        // Arrange
        let mut fixture = Fixture::new();
        let id = format!("assistant.filters.{}.lines", kind.activity());
        fixture.click(&id);
        fixture.frame(vec![egui::Event::Text("First".into())]);
        // Act
        let mut events = vec![];
        for input in [
            vec![key(egui::Key::Enter, true)],
            vec![key(egui::Key::Enter, false)],
            vec![key(egui::Key::Enter, true)],
            vec![egui::Event::Text("Bef".into())],
        ] {
            events.extend(fixture.frame(input));
        }
        // Assert
        assert_eq!(
            fixture
                .server
                .config_editor
                .filter_view()
                .config
                .get(kind)
                .lines,
            ["First", "", "Bef"]
        );
        assert_eq!(fixture.ctx.memory(|m| m.focused()), Some(egui::Id::new(id)));
        assert!(fixture.ctx.egui_wants_keyboard_input());
        assert_eq!(fixture.model.chat_focus, ChatFocus::None);
        assert!(!events.iter().any(|e| matches!(
            e,
            UiEvent::ChatSubmit(_) | UiEvent::ChatFocus(ChatFocus::Draft)
        )));
    }
}

#[test]
fn each_checkbox_preserves_memo_and_activity_while_emitting_source_switch() {
    for kind in Kind::ALL {
        // Arrange
        let mut fixture = Fixture::new();
        fixture
            .server
            .config_editor
            .edit_filters(Command::Edit(Edit::Lines(kind, "甲\n\n甲".into())));
        fixture.frame(vec![]);
        let activity = fixture.server.config_editor.draft.activities[0].enabled;
        // Act
        let events = fixture.click(&format!("assistant.filters.{}.enabled", kind.activity()));
        // Assert
        assert!(events.iter().any(|event| matches!(event,UiEvent::AssistantFilters(Command::Edit(Edit::Enabled(k,true))) if *k==kind)));
        assert!(
            fixture
                .server
                .config_editor
                .filter_view()
                .config
                .get(kind)
                .enabled
        );
        assert_eq!(
            fixture
                .server
                .config_editor
                .filter_view()
                .config
                .get(kind)
                .lines,
            ["甲", "", "甲"]
        );
        assert_eq!(
            fixture.server.config_editor.draft.activities[0].enabled,
            activity
        );
    }
}

#[test]
fn unavailable_conflicted_saving_or_old_version_page_emits_no_edits() {
    for boundary in 0..4 {
        // Arrange
        let mut fixture = Fixture::new();
        match boundary {
            0 => fixture.server.config_editor.initialized = false,
            1 => fixture.server.config_editor.conflict = true,
            2 => fixture.server.config_editor.saving = true,
            _ => fixture.server.config_editor.config_version = 6,
        }
        fixture.frame(vec![]);
        // Act
        let mut events = fixture.click("assistant.filters.0.enabled");
        events.extend(fixture.click("assistant.filters.0.lines"));
        events.extend(fixture.frame(vec![egui::Event::Text("不可输入".into())]));
        // Assert
        assert!(!events
            .iter()
            .any(|event| matches!(event, UiEvent::AssistantFilters(_))));
        assert!(fixture.server.config_editor.draft.activities.is_empty());
    }
}

fn select_all_backspace_and_retype(flags: &str) -> Vec<String> {
    // Arrange
    let kind = Kind::ALL[0];
    let mut fixture = Fixture::new();
    let id = format!("assistant.filters.{}.lines", kind.activity());
    fixture.click(&id);
    fixture.frame(vec![egui::Event::Text("药草".into())]);
    let select_all = crate::screen_ui::ime::AgentMessage::decode("shortcut", format!("{flags}:a"))
        .expect("browser agent select-all chord")
        .into_egui_events();

    // Act
    fixture.frame(select_all);
    fixture.frame(vec![key(egui::Key::Backspace, true)]);
    fixture.frame(vec![key(egui::Key::Backspace, false)]);
    fixture.frame(vec![egui::Event::Text("初级药草".into())]);

    // Assert (by the callers)
    fixture
        .server
        .config_editor
        .filter_view()
        .config
        .get(kind)
        .lines
        .clone()
}

#[test]
fn mac_command_a_then_backspace_replaces_the_memo() {
    assert_eq!(select_all_backspace_and_retype("01001"), ["初级药草"]);
}

#[test]
fn windows_control_a_then_backspace_replaces_the_memo() {
    assert_eq!(select_all_backspace_and_retype("10000"), ["初级药草"]);
}
