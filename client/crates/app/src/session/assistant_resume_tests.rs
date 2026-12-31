//! 断线续挂: a running 仙侣助手 resumes after the automatic reconnect, and
//! only then.

use super::*;

mod press;

const HERO: &str = "少侠";

/// The session, its assistant status and the resume memory, followed every
/// step like the platform loops do (the platforms clear the status when the
/// link drops and when a connection opens).
struct Harness {
    state: SessionState,
    view: AssistantResumeView,
    resume: AssistantResume,
    starts: usize,
    stops: usize,
}

impl Harness {
    /// In the game with the assistant `running` (or stopped).
    fn in_game(running: bool) -> Self {
        let mut state = SessionState::automatic("player", "secret", HERO);
        update_session(&mut state, SessionEvent::EnteredGame);
        let mut harness = Self {
            state,
            view: status(running),
            resume: AssistantResume::new(),
            starts: 0,
            stops: 0,
        };
        harness.follow();
        harness
    }

    fn follow(&mut self) {
        match self.resume.follow(&self.state, self.view) {
            Some(AssistantOrder::Start) => self.starts += 1,
            Some(AssistantOrder::Stop) => self.stops += 1,
            None => return,
        }
        self.resume.sent((self.starts + self.stops) as u64);
    }

    /// The player clicks the run control.
    fn press(&mut self, start: bool) {
        self.resume.press(start, &self.state, self.view);
        self.follow();
    }

    /// The server refuses the last order.
    fn refuse(&mut self) {
        self.resume.answered((self.starts + self.stops) as u64, 7);
        self.follow();
    }

    fn step(&mut self, event: SessionEvent) {
        update_session(&mut self.state, event);
        self.follow();
    }

    /// The assistant status of the current session changes.
    fn status(&mut self, view: AssistantResumeView) {
        self.view = view;
        self.follow();
    }

    fn drop_link(&mut self) {
        update_session(&mut self.state, SessionEvent::ConnectionInterrupted);
        self.view = AssistantResumeView::default();
        self.follow();
    }

    /// The backoff elapses, the token login answers with `characters` and,
    /// when `HERO` is among them, the reconnect enters it again.
    fn reconnect_with(&mut self, characters: &[&str]) {
        self.step(SessionEvent::ReconnectDue);
        self.step(SessionEvent::LoginSucceeded(lobby(characters)));
        if self.state.screen == SessionScreen::EnteringGame {
            self.step(SessionEvent::EnteredGame);
        }
    }

    fn reconnect(&mut self) {
        self.reconnect_with(&[HERO]);
    }
}

fn lobby(names: &[&str]) -> Vec<LobbyCharacter> {
    names
        .iter()
        .map(|name| LobbyCharacter {
            name: (*name).into(),
            ..Default::default()
        })
        .collect()
}

/// A synchronized status: running, or stopped and ready to start.
fn status(running: bool) -> AssistantResumeView {
    AssistantResumeView {
        synchronized: true,
        running,
        can_start: !running,
        saving: false,
        revision: u64::from(running),
    }
}

#[test]
fn running_assistant_resumes_once_after_the_reconnect() {
    // Arrange
    let mut harness = Harness::in_game(true);
    harness.drop_link();
    harness.reconnect();

    // Act: the new session's status arrives (stopped), then more frames.
    harness.status(status(false));
    harness.follow();

    // Assert
    assert_eq!(harness.state.screen, SessionScreen::Game);
    assert_eq!(harness.starts, 1);
}

#[test]
fn resume_waits_for_the_new_sessions_assistant_status() {
    // Arrange
    let mut harness = Harness::in_game(true);
    harness.drop_link();

    // Act
    harness.reconnect();

    // Assert
    assert_eq!(harness.starts, 0);
    assert_eq!(harness.resume.pending_character(), Some(HERO));
}

#[test]
fn resume_does_not_start_while_the_reconnect_runs() {
    // Arrange
    let mut harness = Harness::in_game(true);
    harness.drop_link();

    // Act: a stale idle status while still connecting.
    harness.status(status(false));

    // Assert
    assert_eq!(harness.starts, 0);
    assert_eq!(harness.resume.pending_character(), Some(HERO));
}

#[test]
fn failed_reconnect_attempts_keep_the_run_to_resume() {
    // Arrange: the first attempt fails.
    let mut harness = Harness::in_game(true);
    harness.drop_link();
    harness.step(SessionEvent::ReconnectDue);
    harness.drop_link();
    harness.reconnect();

    // Act
    harness.status(status(false));

    // Assert
    assert_eq!(harness.starts, 1);
}

#[test]
fn assistant_stopped_by_hand_before_the_drop_does_not_resume() {
    // Arrange: running, then stopped by hand.
    let mut harness = Harness::in_game(true);
    harness.status(status(false));
    harness.drop_link();
    harness.reconnect();

    // Act
    harness.status(status(false));

    // Assert
    assert_eq!(harness.starts, 0);
    assert_eq!(harness.resume.pending_character(), None);
}

#[test]
fn logout_does_not_resume_on_the_next_login() {
    // Arrange: 返回登录, the server closes the link, the player logs in again.
    let mut harness = Harness::in_game(true);
    harness.step(SessionEvent::LogoutRequested(LogoutKind::ReturnToLogin));
    harness.drop_link();
    harness.step(SessionEvent::EditPassword("secret".into()));
    harness.step(SessionEvent::SubmitLogin);
    harness.step(SessionEvent::LoginSucceeded(lobby(&[HERO])));
    harness.step(SessionEvent::SubmitSelectedCharacter);
    harness.step(SessionEvent::EnteredGame);

    // Act
    harness.status(status(false));

    // Assert
    assert_eq!(harness.state.screen, SessionScreen::Game);
    assert_eq!(harness.starts, 0);
}

#[test]
fn back_to_login_during_the_reconnect_forgets_the_run() {
    // Arrange
    let mut harness = Harness::in_game(true);
    harness.drop_link();

    // Act
    harness.step(SessionEvent::BackToLogin);

    // Assert
    assert_eq!(harness.resume.pending_character(), None);
}

#[test]
fn reconnect_into_another_character_does_not_resume() {
    // Arrange: the remembered character is gone from the list, so the
    // reconnect stops at character select and the player picks another.
    let mut harness = Harness::in_game(true);
    harness.drop_link();
    harness.reconnect_with(&["小虾"]);
    harness.step(SessionEvent::SubmitSelectedCharacter);
    harness.step(SessionEvent::EnteredGame);

    // Act
    harness.status(status(false));

    // Assert
    assert_eq!(harness.state.active_character.as_deref(), Some("小虾"));
    assert_eq!(harness.starts, 0);
}

#[test]
fn kick_forgets_the_run() {
    // Arrange
    let mut harness = Harness::in_game(true);
    harness.drop_link();

    // Act
    harness.step(SessionEvent::Kicked(String::new()));

    // Assert
    assert_eq!(harness.resume.pending_character(), None);
}

#[test]
fn assistant_already_running_after_the_reconnect_is_left_alone() {
    // Arrange
    let mut harness = Harness::in_game(true);
    harness.drop_link();
    harness.reconnect();

    // Act
    harness.status(status(true));

    // Assert
    assert_eq!(harness.starts, 0);
    assert_eq!(harness.resume.pending_character(), None);
}

#[test]
fn resume_waits_until_the_assistant_can_start() {
    // Arrange: configuration bindings not loaded yet.
    let mut harness = Harness::in_game(true);
    harness.drop_link();
    harness.reconnect();
    harness.status(AssistantResumeView {
        synchronized: true,
        running: false,
        can_start: false,
        saving: false,
        revision: 0,
    });
    let early = harness.starts;

    // Act
    harness.status(status(false));

    // Assert
    assert_eq!(early, 0);
    assert_eq!(harness.starts, 1);
}

#[test]
fn second_drop_before_the_resumed_start_keeps_the_run() {
    // Arrange: back in game, the link drops again before the status came.
    let mut harness = Harness::in_game(true);
    harness.drop_link();
    harness.reconnect();
    harness.drop_link();
    harness.reconnect();

    // Act
    harness.status(status(false));

    // Assert
    assert_eq!(harness.starts, 1);
}

#[test]
fn resumed_run_drops_again_and_resumes_again() {
    // Arrange: resumed and running, then the link drops a second time.
    let mut harness = Harness::in_game(true);
    harness.drop_link();
    harness.reconnect();
    harness.status(status(false));
    harness.status(status(true));
    harness.drop_link();
    harness.reconnect();

    // Act
    harness.status(status(false));

    // Assert
    assert_eq!(harness.starts, 2);
}

#[test]
fn remembered_login_at_game_start_does_not_start_the_assistant() {
    // Arrange: a new process logs in with its stored token.
    let mut resume = AssistantResume::new();
    let mut state = SessionState::remembered_login("player", HERO, ResumeToken("t".into()));
    resume.follow(&state, AssistantResumeView::default());
    update_session(&mut state, SessionEvent::LoginSucceeded(lobby(&[HERO])));
    update_session(&mut state, SessionEvent::EnteredGame);

    // Act
    let started = resume.follow(&state, status(false));

    // Assert
    assert_eq!(started, None);
}
