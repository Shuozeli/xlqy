use super::*;

#[test]
fn online_login_switch_requests_offline_mode() {
    // Arrange
    let mut state = SessionState {
        play_mode: Some(PlayMode::Online),
        ..Default::default()
    };

    // Act
    let effects = update_session(&mut state, SessionEvent::SwitchPlayMode);

    // Assert
    assert_eq!(
        effects,
        vec![SessionEffect::SwitchPlayMode(PlayMode::Offline)]
    );
    assert_eq!(state.status, "正在切换到单机版，请稍等………");
}

#[test]
fn offline_login_switch_requests_online_mode() {
    // Arrange
    let mut state = SessionState {
        play_mode: Some(PlayMode::Offline),
        ..Default::default()
    };

    // Act
    let effects = update_session(&mut state, SessionEvent::SwitchPlayMode);

    // Assert
    assert_eq!(
        effects,
        vec![SessionEffect::SwitchPlayMode(PlayMode::Online)]
    );
}

#[test]
fn switch_is_ignored_when_play_mode_is_unknown() {
    // Arrange
    let mut state = SessionState::default();
    let before = state.clone();

    // Act
    let effects = update_session(&mut state, SessionEvent::SwitchPlayMode);

    // Assert
    assert!(effects.is_empty());
    assert_eq!(state, before);
}

#[test]
fn switch_is_ignored_away_from_the_login_form() {
    // Arrange
    let mut state = SessionState {
        screen: SessionScreen::Connecting,
        play_mode: Some(PlayMode::Online),
        ..Default::default()
    };
    let before = state.clone();

    // Act
    let effects = update_session(&mut state, SessionEvent::SwitchPlayMode);

    // Assert
    assert!(effects.is_empty());
    assert_eq!(state, before);
}

#[test]
fn play_mode_names_match_the_shell_protocol_and_labels() {
    // Arrange
    let modes = [PlayMode::Online, PlayMode::Offline];

    // Act
    let names = modes.map(|mode| (mode.key(), mode.label(), mode.other()));

    // Assert
    assert_eq!(
        names,
        [
            ("online", "联网版", PlayMode::Offline),
            ("offline", "单机版", PlayMode::Online),
        ]
    );
}
