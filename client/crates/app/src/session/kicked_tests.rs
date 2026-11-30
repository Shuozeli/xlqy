use super::*;

fn in_game() -> SessionState {
    SessionState {
        screen: SessionScreen::Game,
        account: "takeover".into(),
        password: "secret".into(),
        active_character: Some("网页角色".into()),
        characters: vec![LobbyCharacter {
            name: "网页角色".into(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

#[test]
fn kick_returns_to_login_with_the_server_reason() {
    // Arrange
    let mut state = in_game();

    // Act
    let effects = update_session(
        &mut state,
        SessionEvent::Kicked("您的帐号已在别处登录".into()),
    );

    // Assert
    assert_eq!(state.screen, SessionScreen::Login);
    assert_eq!(state.status, "您的帐号已在别处登录");
    assert!(state.password.is_empty());
    assert_eq!(state.active_character, None);
    assert_eq!(effects, vec![SessionEffect::ForgetLogin { token: None, revoke: false }, SessionEffect::Disconnect]);
}

#[test]
fn connection_close_after_a_kick_does_not_reconnect_or_hide_the_reason() {
    // Arrange
    let mut state = in_game();
    update_session(
        &mut state,
        SessionEvent::Kicked("您的帐号已在别处登录".into()),
    );

    // Act
    let effects = update_session(&mut state, SessionEvent::ConnectionInterrupted);

    // Assert
    assert!(
        effects.is_empty(),
        "no reconnect after a takeover: {effects:?}"
    );
    assert!(!state.reconnecting());
    assert_eq!(state.status, "您的帐号已在别处登录");
}

#[test]
fn kick_without_a_reason_shows_the_connection_lost_message() {
    // Arrange
    let mut state = in_game();

    // Act
    update_session(&mut state, SessionEvent::Kicked("  ".into()));

    // Assert
    assert_eq!(state.status, "连接已断开，请重新登录");
}
