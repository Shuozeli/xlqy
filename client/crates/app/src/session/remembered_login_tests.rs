//! 记住登录状态: remembered login across game starts (2026-11-23).
use super::*;

fn token(value: &str) -> ResumeToken {
    ResumeToken(value.into())
}

fn remembered() -> SessionState {
    SessionState::remembered_login("player", "少侠", token("stored"))
}

fn game_session_with_token() -> SessionState {
    let mut state = SessionState::automatic("player", "secret", "少侠");
    update_session(&mut state, SessionEvent::EnteredGame);
    update_session(&mut state, SessionEvent::ResumeTokenIssued(token("t-1")));
    state
}

#[test]
fn both_remember_boxes_start_checked() {
    // Arrange / Act
    let state = SessionState::default();

    // Assert
    assert!(state.remember_account && state.remember_login);
}

#[test]
fn a_remembered_login_opens_with_its_token_and_no_password() {
    // Arrange
    let state = remembered();

    // Act
    let effect = state.remembered_login_connect();

    // Assert
    assert_eq!(state.screen, SessionScreen::Connecting);
    assert!(
        !state.in_game_world() && state.is_login_connecting(),
        "startup auto-login renders the locked login UI instead of an in-game black standby"
    );
    assert_eq!(
        effect,
        SessionEffect::Connect {
            account: "player".into(),
            password: String::new(),
            remember_account: true,
            resume_token: Some(token("stored")),
        }
    );
}

#[test]
fn a_remembered_login_enters_its_character_and_announces_nothing() {
    // Arrange
    let mut state = remembered();
    let characters = vec![LobbyCharacter {
        name: "少侠".into(),
        ..Default::default()
    }];
    let selected = update_session(&mut state, SessionEvent::LoginSucceeded(characters));

    // Act
    let entered = update_session(&mut state, SessionEvent::EnteredGame);

    // Assert
    assert_eq!(selected, vec![SessionEffect::SelectCharacter("少侠".into())]);
    assert_eq!(state.screen, SessionScreen::Game);
    assert!(!state.reconnecting() && !state.auto_login);
    assert_eq!(
        entered,
        vec![SessionEffect::PersistLogin {
            account: "player".into(),
            character: "少侠".into(),
            token: token("stored"),
        }]
    );
}

#[test]
fn a_refused_remembered_login_shows_the_login_screen_and_forgets_the_token() {
    // Arrange
    let mut state = remembered();

    // Act
    let effects = update_session(
        &mut state,
        SessionEvent::LoginFailed("登录已失效，请重新登录".into()),
    );

    // Assert
    assert_eq!(state.screen, SessionScreen::Login);
    assert_eq!(state.status, "登录已失效，请重新登录");
    assert_eq!(
        effects,
        vec![SessionEffect::ForgetLogin {
            token: Some(token("stored")),
            revoke: false,
        }]
    );
}

#[test]
fn a_remembered_login_waits_out_a_server_that_is_down() {
    // Arrange
    let mut state = remembered();

    // Act
    let effects = update_session(&mut state, SessionEvent::ConnectionInterrupted);

    // Assert
    assert_eq!(state.screen, SessionScreen::Connecting);
    assert!(matches!(effects.as_slice(), [SessionEffect::ScheduleReconnect(_)]));
}

#[test]
fn entering_the_game_remembers_the_login_only_when_checked() {
    // Arrange
    let mut kept = game_session_with_token();
    let mut unchecked = kept.clone();
    unchecked.remember_login = false;

    // Act
    let kept_effects = update_session(&mut kept, SessionEvent::EnteredGame);
    let unchecked_effects = update_session(&mut unchecked, SessionEvent::EnteredGame);

    // Assert
    assert!(matches!(kept_effects.as_slice(), [SessionEffect::PersistLogin { .. }]));
    assert!(unchecked_effects.is_empty());
    assert_eq!(unchecked.resume_token, Some(token("t-1")), "still used to reconnect");
}

#[test]
fn unchecking_remember_login_forgets_it_here_and_on_the_server() {
    // Arrange
    let mut state = SessionState::default();

    // Act
    let effects = update_session(&mut state, SessionEvent::ToggleRememberLogin);

    // Assert
    assert!(!state.remember_login);
    assert_eq!(
        effects,
        vec![SessionEffect::ForgetLogin {
            token: None,
            revoke: true,
        }]
    );
}

#[test]
fn switching_account_revokes_the_login_before_disconnecting() {
    // Arrange
    let mut state = game_session_with_token();

    // Act
    let effects = update_session(&mut state, SessionEvent::BackToLogin);

    // Assert
    assert_eq!(
        effects,
        vec![
            SessionEffect::ForgetLogin {
                token: Some(token("t-1")),
                revoke: true,
            },
            SessionEffect::Disconnect,
        ]
    );
    assert_eq!(state.resume_token, None);
}

#[test]
fn a_dropped_link_on_the_character_screen_reconnects_with_the_token() {
    // Arrange
    let mut state = SessionState::default();
    update_session(&mut state, SessionEvent::EditAccount("player".into()));
    update_session(&mut state, SessionEvent::EditPassword("secret".into()));
    update_session(&mut state, SessionEvent::SubmitLogin);
    update_session(&mut state, SessionEvent::LoginSucceeded(Vec::new()));
    update_session(&mut state, SessionEvent::ResumeTokenIssued(token("t-1")));

    // Act
    let effects = update_session(&mut state, SessionEvent::ConnectionInterrupted);

    // Assert
    assert!(matches!(effects.as_slice(), [SessionEffect::ScheduleReconnect(_)]));
    assert_ne!(state.screen, SessionScreen::Login);
}

#[test]
fn quitting_the_game_keeps_the_remembered_login() {
    // Arrange
    let mut state = game_session_with_token();
    update_session(&mut state, SessionEvent::LogoutRequested(LogoutKind::Quit));

    // Act
    let effects = update_session(&mut state, SessionEvent::ConnectionInterrupted);

    // Assert
    assert_eq!(effects, vec![SessionEffect::CloseApp]);
    assert!(
        !effects.iter().any(|effect| matches!(effect, SessionEffect::ForgetLogin { .. })),
        "the next start logs straight in"
    );
}

#[test]
fn returning_to_login_forgets_and_revokes_the_remembered_login() {
    // Arrange
    let mut state = game_session_with_token();
    update_session(
        &mut state,
        SessionEvent::LogoutRequested(LogoutKind::ReturnToLogin),
    );

    // Act
    let effects = update_session(&mut state, SessionEvent::ConnectionInterrupted);

    // Assert
    assert_eq!(state.screen, SessionScreen::Login);
    assert_eq!(
        effects,
        vec![SessionEffect::ForgetLogin {
            token: Some(token("t-1")),
            revoke: true,
        }]
    );
}

#[test]
fn an_explicit_logout_after_quitting_still_revokes_the_kept_token() {
    // Arrange
    let mut state = game_session_with_token();
    update_session(&mut state, SessionEvent::LogoutRequested(LogoutKind::Quit));
    update_session(&mut state, SessionEvent::ConnectionInterrupted);

    // Act
    let effects = update_session(&mut state, SessionEvent::BackToLogin);

    // Assert
    assert_eq!(
        effects,
        vec![
            SessionEffect::ForgetLogin {
                token: Some(token("t-1")),
                revoke: true,
            },
            SessionEffect::Disconnect,
        ]
    );
}

#[test]
fn a_remembered_start_up_login_waiting_for_the_server_shows_login_progress() {
    // Arrange
    let mut state = remembered();

    // Act
    let effects = update_session(&mut state, SessionEvent::ConnectionInterrupted);

    // Assert
    assert!(matches!(effects.as_slice(), [SessionEffect::ScheduleReconnect(_)]));
    assert_eq!(state.reconnect_message(), Some("正在登录服务器，请稍等………"));
}

#[test]
fn a_remembered_start_up_login_entering_its_character_shows_login_progress() {
    // Arrange
    let mut state = remembered();
    let characters = vec![LobbyCharacter {
        name: "少侠".into(),
        ..Default::default()
    }];

    // Act
    update_session(&mut state, SessionEvent::LoginSucceeded(characters));

    // Assert
    assert_eq!(state.status, "正在登录服务器，请稍等………");
}

#[test]
fn a_drop_after_a_remembered_login_entered_the_game_is_a_real_reconnect() {
    // Arrange
    let mut state = remembered();
    update_session(&mut state, SessionEvent::EnteredGame);

    // Act
    update_session(&mut state, SessionEvent::ConnectionInterrupted);

    // Assert
    assert_eq!(state.status, "连接中断，正在重连…");
    assert!(state.in_game_world());
}

#[test]
fn duplicate_submit_login_while_connecting_is_ignored() {
    // Arrange
    let mut state = SessionState::default();
    update_session(&mut state, SessionEvent::EditAccount("player".into()));
    update_session(&mut state, SessionEvent::EditPassword("secret".into()));
    let first = update_session(&mut state, SessionEvent::SubmitLogin);

    // Act
    let second = update_session(&mut state, SessionEvent::SubmitLogin);
    let register = update_session(&mut state, SessionEvent::SubmitRegistration);

    // Assert
    assert_eq!(first.len(), 1);
    assert!(second.is_empty(), "must never emit a second Connect while connecting");
    assert!(register.is_empty());
    assert_eq!(state.screen, SessionScreen::Connecting);
}

#[test]
fn cancelling_a_blocked_auto_login_returns_to_editable_login_and_ignores_stale_events() {
    // Arrange
    let mut state = remembered();

    // Act
    let cancelled = update_session(&mut state, SessionEvent::BackToLogin);
    let stale_login = update_session(&mut state, SessionEvent::LoginSucceeded(Vec::new()));
    let stale_world = update_session(&mut state, SessionEvent::EnteredGame);

    // Assert
    assert_eq!(state.screen, SessionScreen::Login);
    assert_eq!(state.account, "player");
    assert!(!state.auto_login && !state.reconnecting() && !state.in_game_world());
    assert_eq!(
        cancelled,
        vec![
            SessionEffect::ForgetLogin {
                token: Some(token("stored")),
                revoke: true,
            },
            SessionEffect::Disconnect,
        ]
    );
    assert!(stale_login.is_empty());
    assert!(stale_world.is_empty());
    assert_eq!(state.screen, SessionScreen::Login);
}

#[test]
fn duplicate_submit_selected_character_while_entering_game_is_ignored() {
    // Arrange
    let mut state = SessionState {
        screen: SessionScreen::CharacterSelect,
        characters: vec![LobbyCharacter {
            name: "少侠".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let first = update_session(&mut state, SessionEvent::SubmitSelectedCharacter);

    // Act
    let second = update_session(&mut state, SessionEvent::SubmitSelectedCharacter);

    // Assert
    assert_eq!(first, vec![SessionEffect::SelectCharacter("少侠".into())]);
    assert!(second.is_empty());
    assert_eq!(state.screen, SessionScreen::EnteringGame);
}
