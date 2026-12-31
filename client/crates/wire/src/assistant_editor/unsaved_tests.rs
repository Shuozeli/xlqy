use super::*;
use xlqy_app::{update_session, SessionEvent};
use xlqy_app::LobbyCharacter;
use xlqy_core::assistant::CONFIG_SCHEMA_VERSION;

const HERO: &str = "少侠";

/// The session, the editor and the memory, followed like the clients do.
struct Harness {
    state: SessionState,
    editor: AssistantConfigEditor,
    unsaved: UnsavedSettings,
    /// The saves sent again.
    sent: Vec<u64>,
}

fn settings(lines: &[&str]) -> AssistantConfigState {
    let mut settings = AssistantConfigState::default();
    settings.chat.lines = lines.iter().map(|line| (*line).into()).collect();
    settings
}

impl Harness {
    /// In the game; the server holds the settings of revision 1.
    fn in_game() -> Self {
        let mut state = SessionState::automatic("player", "secret", HERO);
        update_session(&mut state, SessionEvent::EnteredGame);
        let mut editor = AssistantConfigEditor::default();
        editor.apply_server(CONFIG_SCHEMA_VERSION, 1, settings(&["old"]));
        Self { state, editor, unsaved: UnsavedSettings::new(), sent: Vec::new() }
    }

    fn follow(&mut self) {
        self.sent.extend(self.unsaved.follow(&self.state, &mut self.editor, || 90));
    }

    /// 应用设置 with `lines`.
    fn save(&mut self, lines: &[&str]) {
        self.editor.draft = settings(lines);
        self.editor.begin_save(5).unwrap();
        self.follow();
    }

    fn drop_link(&mut self) {
        update_session(&mut self.state, SessionEvent::ConnectionInterrupted);
        self.editor = AssistantConfigEditor::default();
        self.follow();
    }

    /// Back in the game, where the server holds `lines`.
    fn reconnect(&mut self, lines: &[&str]) {
        let hero = LobbyCharacter { name: HERO.into(), ..Default::default() };
        for event in [
            SessionEvent::ReconnectDue,
            SessionEvent::LoginSucceeded(vec![hero]),
            SessionEvent::EnteredGame,
        ] {
            update_session(&mut self.state, event);
            self.follow();
        }
        self.editor.apply_server(CONFIG_SCHEMA_VERSION, 1, settings(lines));
        self.follow();
    }
}

#[test]
fn settings_without_an_answer_are_saved_again_once() {
    // Arrange
    let mut harness = Harness::in_game();
    harness.save(&["new"]);
    harness.drop_link();
    let waited = harness.unsaved.waiting();

    // Act
    harness.reconnect(&["old"]);
    harness.follow();

    // Assert
    assert!(waited);
    assert_eq!(harness.sent, [90]);
    assert!(harness.editor.saving);
    assert_eq!(harness.editor.draft, settings(&["new"]));
    assert!(!harness.unsaved.waiting());
}

#[test]
fn settings_that_had_arrived_are_not_sent_again() {
    // Arrange
    let mut harness = Harness::in_game();
    harness.save(&["new"]);
    harness.drop_link();

    // Act
    harness.reconnect(&["new"]);

    // Assert
    assert!(harness.sent.is_empty());
    assert!(!harness.editor.saving && !harness.editor.dirty);
}

#[test]
fn an_answered_save_is_over() {
    // Arrange
    let mut harness = Harness::in_game();
    harness.save(&["new"]);
    harness.editor.apply_server(CONFIG_SCHEMA_VERSION, 2, settings(&["new"]));
    harness.follow();
    harness.drop_link();

    // Act
    harness.reconnect(&["old"]);

    // Assert
    assert!(harness.sent.is_empty());
}

#[test]
fn a_change_that_was_not_applied_is_not_saved_by_itself() {
    // Arrange
    let mut harness = Harness::in_game();
    harness.editor.draft = settings(&["draft"]);
    harness.editor.dirty = true;
    harness.follow();
    harness.drop_link();

    // Act
    harness.reconnect(&["old"]);

    // Assert
    assert!(harness.sent.is_empty());
    assert_eq!(harness.editor.draft, settings(&["old"]));
}

#[test]
fn the_login_screen_forgets_the_settings() {
    // Arrange
    let mut harness = Harness::in_game();
    harness.save(&["new"]);
    harness.drop_link();

    // Act
    update_session(&mut harness.state, SessionEvent::BackToLogin);
    harness.follow();

    // Assert
    assert!(!harness.unsaved.waiting());
}

#[test]
fn a_second_drop_before_the_answer_saves_them_after_the_next_reconnect() {
    // Arrange
    let mut harness = Harness::in_game();
    harness.save(&["new"]);
    harness.drop_link();
    harness.reconnect(&["old"]);
    harness.drop_link();

    // Act
    harness.reconnect(&["old"]);

    // Assert
    assert_eq!(harness.sent, [90, 90]);
}
