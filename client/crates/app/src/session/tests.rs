use super::*;

#[test]
fn restored_document_connection_loss_returns_to_login_without_reconnecting() {
    // Arrange
    let mut state = SessionState {
        screen: SessionScreen::Game,
        account: "navigation-player".into(),
        characters: vec![LobbyCharacter {
            name: "药测1".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let characters = state.characters.clone();

    // Act
    let effects = update_session(&mut state, SessionEvent::ConnectionLost);

    // Assert
    assert_eq!(state.screen, SessionScreen::Login);
    assert_eq!(state.status, "连接已断开，请重新登录");
    assert_eq!(state.account, "navigation-player");
    assert_eq!(state.characters, characters);
    assert!(effects.is_empty());
}

#[test]
fn repeated_connection_loss_preserves_the_existing_login_message() {
    // Arrange
    let mut state = SessionState {
        status: "连接已断开，请重新登录".into(),
        ..Default::default()
    };
    let before = state.clone();

    // Act
    let effects = update_session(&mut state, SessionEvent::ConnectionLost);

    // Assert
    assert_eq!(state, before);
    assert!(effects.is_empty());
}

#[test]
fn blank_login_stays_on_source_login_screen() {
    // Arrange
    let mut state = SessionState::default();

    // Act
    let effects = update_session(&mut state, SessionEvent::SubmitLogin);

    // Assert
    assert!(effects.is_empty());
    assert_eq!(state.screen, SessionScreen::Login);
    assert_eq!(state.status, "请输入游戏账号和密码");
}

#[test]
fn registration_uses_the_test_servers_first_login_registration() {
    // Arrange
    let mut state = SessionState {
        account: "新账号".into(),
        password: "任意密码".into(),
        remember_account: true,
        ..Default::default()
    };

    // Act
    let effects = update_session(&mut state, SessionEvent::SubmitRegistration);

    // Assert
    assert_eq!(state.screen, SessionScreen::Connecting);
    assert_eq!(
        effects,
        vec![SessionEffect::Connect {
            account: "新账号".into(),
            password: "任意密码".into(),
            remember_account: true,
            resume_token: None,
        }]
    );
}

#[test]
fn taoist_female_creation_emits_the_original_source_values() {
    // Arrange
    let mut state = SessionState {
        screen: SessionScreen::CharacterCreate,
        new_character_name: "测试道士".into(),
        archetype: SourceArchetype::TaoistFemale,
        ..Default::default()
    };

    // Act
    let effects = update_session(&mut state, SessionEvent::SubmitCharacterCreate);

    // Assert
    assert_eq!(state.screen, SessionScreen::EnteringGame);
    assert_eq!(
        effects,
        vec![SessionEffect::CreateCharacter {
            name: "测试道士".into(),
            gender: 1,
            portrait: 0,
            profession: 2,
        }]
    );
}

#[test]
fn login_result_keeps_character_selection_separate_from_entering_game() {
    // Arrange
    let character = LobbyCharacter {
        name: "少侠".into(),
        level: 12,
        profession: 1,
        gender: 0,
        map: "杭州城".into(),
        portrait: 0,
    };
    let mut state = SessionState::automatic("account", "password", "");

    // Act
    update_session(
        &mut state,
        SessionEvent::LoginSucceeded(vec![character.clone()]),
    );
    let select_effects = update_session(&mut state, SessionEvent::SubmitSelectedCharacter);

    // Assert
    assert_eq!(state.screen, SessionScreen::EnteringGame);
    assert_eq!(
        select_effects,
        vec![SessionEffect::SelectCharacter(character.name)]
    );
}

#[test]
fn invalid_lobby_archetype_cannot_enter_the_game() {
    // Arrange
    let mut state = SessionState {
        screen: SessionScreen::CharacterSelect,
        characters: vec![LobbyCharacter {
            name: "损坏角色".into(),
            profession: 99,
            gender: 99,
            ..Default::default()
        }],
        ..Default::default()
    };

    // Act
    let effects = update_session(&mut state, SessionEvent::SubmitSelectedCharacter);

    // Assert
    assert!(effects.is_empty());
    assert_eq!(state.screen, SessionScreen::CharacterSelect);
    assert_eq!(state.status, "角色数据无效，请重新登录");
    assert_eq!(state.characters[0].archetype(), None);
}

#[test]
fn failed_character_select_stays_on_character_select_with_the_message() {
    // Arrange
    let mut state = SessionState {
        screen: SessionScreen::EnteringGame,
        characters: vec![LobbyCharacter {
            name: "少侠".into(),
            ..Default::default()
        }],
        ..Default::default()
    };

    // Act
    let effects = update_session(
        &mut state,
        SessionEvent::CharacterSelectFailed("角色数据读取失败".into()),
    );

    // Assert
    assert!(effects.is_empty());
    assert_eq!(state.screen, SessionScreen::CharacterSelect);
    assert_eq!(state.status, "角色数据读取失败");
    assert_eq!(state.characters.len(), 1);
}

#[test]
fn a_single_chinese_character_name_meets_the_two_byte_minimum() {
    // Arrange
    let mut state = SessionState {
        screen: SessionScreen::CharacterCreate,
        new_character_name: "侠".into(),
        ..Default::default()
    };

    // Act
    let effects = update_session(&mut state, SessionEvent::SubmitCharacterCreate);

    // Assert
    assert_eq!(state.screen, SessionScreen::EnteringGame);
    assert!(matches!(
        effects.as_slice(),
        [SessionEffect::CreateCharacter { name, .. }] if name == "侠"
    ));
}

#[test]
fn a_single_ascii_character_name_is_too_short() {
    // Arrange
    let mut state = SessionState {
        screen: SessionScreen::CharacterCreate,
        new_character_name: "a".into(),
        ..Default::default()
    };

    // Act
    let effects = update_session(&mut state, SessionEvent::SubmitCharacterCreate);

    // Assert
    assert!(effects.is_empty());
    assert_eq!(state.status, "角色名称太短");
}

#[test]
fn character_name_edits_are_limited_to_fourteen_source_bytes() {
    // Arrange
    let mut state = SessionState::default();

    // Act
    update_session(
        &mut state,
        SessionEvent::EditCharacterName("仙侣奇缘少年英雄".into()),
    );

    // Assert
    assert_eq!(state.new_character_name, "仙侣奇缘少年英");
}

#[test]
fn opening_character_create_with_four_characters_fails_silently() {
    // Arrange
    let mut state = SessionState {
        screen: SessionScreen::CharacterSelect,
        characters: vec![LobbyCharacter::default(); 4],
        ..Default::default()
    };

    // Act
    let effects = update_session(&mut state, SessionEvent::OpenCharacterCreate);

    // Assert
    assert!(effects.is_empty());
    assert_eq!(state.screen, SessionScreen::CharacterSelect);
    assert!(state.status.is_empty());
}

#[test]
fn login_failure_clears_the_password_and_shows_the_source_message() {
    // Arrange
    let mut state = SessionState::automatic("account", "wrong", "");

    // Act
    update_session(
        &mut state,
        SessionEvent::LoginFailed("Invalid password".into()),
    );

    // Assert
    assert_eq!(state.screen, SessionScreen::Login);
    assert!(state.password.is_empty());
    assert_eq!(state.account, "account");
    assert_eq!(state.status, "你要登录的帐号密码有误");
}

#[test]
fn server_reason_codes_translate_to_source_messages() {
    // Arrange
    let reasons = [
        "account-invalid",
        "password-invalid",
        "character '少侠' is already online",
        "角色名称已经存在",
        "selected source creation map '杭州城' is not loaded",
    ];

    // Act
    let messages = reasons.map(source_failure_message);

    // Assert
    assert_eq!(
        messages,
        [
            "你要登录的帐号不合法".to_owned(),
            "你要登录的帐号密码有误".to_owned(),
            "您要登录的帐号已经在线".to_owned(),
            "角色名称已经存在".to_owned(),
            "操作未成功".to_owned(),
        ]
    );
}

fn in_game_state() -> SessionState {
    SessionState {
        screen: SessionScreen::Game,
        account: "player".into(),
        password: "secret".into(),
        characters: vec![
            LobbyCharacter {
                name: "甲".into(),
                ..Default::default()
            },
            LobbyCharacter {
                name: "少侠".into(),
                ..Default::default()
            },
        ],
        active_character: Some("少侠".into()),
        ..Default::default()
    }
}

#[test]
fn unexpected_disconnect_in_game_reconnects_with_remembered_credentials() {
    // Arrange
    let mut state = in_game_state();

    // Act
    let effects = update_session(&mut state, SessionEvent::ConnectionInterrupted);

    // Assert
    assert_eq!(state.screen, SessionScreen::Connecting);
    assert_eq!(state.status, "连接中断，正在重连…");
    assert_eq!(
        effects,
        vec![SessionEffect::ScheduleReconnect(RECONNECT_FIRST_DELAY)]
    );
}

#[test]
fn reconnect_login_selects_the_remembered_character_again() {
    // Arrange
    let mut state = in_game_state();
    let characters = state.characters.clone();
    update_session(&mut state, SessionEvent::ConnectionInterrupted);

    // Act
    let effects = update_session(&mut state, SessionEvent::LoginSucceeded(characters));

    // Assert
    assert_eq!(state.screen, SessionScreen::EnteringGame);
    assert_eq!(state.selected, 1);
    assert_eq!(effects, vec![SessionEffect::SelectCharacter("少侠".into())]);
}

#[test]
fn reconnected_game_entry_reports_success_and_ends_the_reconnect() {
    // Arrange
    let mut state = in_game_state();
    state.screen = SessionScreen::EnteringGame;
    state.reconnect_attempts = 1;

    // Act
    update_session(&mut state, SessionEvent::EnteredGame);

    // Assert
    assert_eq!(state.screen, SessionScreen::Game);
    assert_eq!(state.status, "断线重连成功……");
    assert!(!state.reconnecting());
}

#[test]
fn interrupted_login_without_a_game_session_returns_to_login() {
    // Arrange
    let mut state = SessionState::automatic("player", "secret", "少侠");

    // Act
    let effects = update_session(&mut state, SessionEvent::ConnectionInterrupted);

    // Assert
    assert!(effects.is_empty());
    assert_eq!(state.screen, SessionScreen::Login);
}

#[test]
fn quit_logout_close_ends_the_session_and_closes_the_app_without_reconnecting() {
    // Arrange
    let mut state = in_game_state();
    update_session(&mut state, SessionEvent::LogoutRequested(LogoutKind::Quit));

    // Act
    let effects = update_session(&mut state, SessionEvent::ConnectionInterrupted);

    // Assert: 退出游戏 keeps the remembered login for the next start.
    assert_eq!(effects, vec![SessionEffect::CloseApp]);
    assert_eq!(state.screen, SessionScreen::Login);
    assert!(state.password.is_empty());
    assert!(state.active_character.is_none());
    assert!(state.pending_logout.is_none());
    assert!(!state.reconnecting());
}

#[test]
fn offline_trust_logout_close_returns_to_login_without_reconnecting() {
    // Arrange
    let mut state = in_game_state();
    update_session(
        &mut state,
        SessionEvent::LogoutRequested(LogoutKind::OfflineTrust),
    );

    // Act
    let effects = update_session(&mut state, SessionEvent::ConnectionInterrupted);

    // Assert
    assert_eq!(effects, vec![SessionEffect::ForgetLogin { token: None, revoke: false }]);
    assert_eq!(state.screen, SessionScreen::Login);
    assert!(state.status.is_empty());
    assert!(state.pending_logout.is_none());
}

#[test]
fn logout_request_keeps_the_game_screen_until_the_server_closes() {
    // Arrange
    let mut state = in_game_state();

    // Act
    let effects = update_session(&mut state, SessionEvent::LogoutRequested(LogoutKind::Quit));

    // Assert
    assert!(effects.is_empty());
    assert_eq!(state.screen, SessionScreen::Game);
    assert_eq!(state.pending_logout, Some(LogoutKind::Quit));
}

#[test]
fn logout_request_outside_the_game_is_ignored() {
    // Arrange
    let mut state = SessionState::default();

    // Act
    update_session(&mut state, SessionEvent::LogoutRequested(LogoutKind::Quit));

    // Assert
    assert!(state.pending_logout.is_none());
}

#[test]
fn logout_timeout_closes_the_connection_then_closes_the_app() {
    // Arrange
    let mut state = in_game_state();
    update_session(&mut state, SessionEvent::LogoutRequested(LogoutKind::Quit));

    // Act
    let effects = update_session(&mut state, SessionEvent::LogoutTimedOut);

    // Assert
    assert_eq!(
        effects,
        vec![SessionEffect::Disconnect, SessionEffect::CloseApp]
    );
    assert_eq!(state.screen, SessionScreen::Login);
    assert!(state.pending_logout.is_none());
}

#[test]
fn refused_offline_trust_keeps_the_player_in_game() {
    // Arrange
    let mut state = in_game_state();
    update_session(
        &mut state,
        SessionEvent::LogoutRequested(LogoutKind::OfflineTrust),
    );

    // Act
    let effects = update_session(&mut state, SessionEvent::LogoutRefused);

    // Assert
    assert!(effects.is_empty());
    assert!(state.pending_logout.is_none());
    assert_eq!(state.screen, SessionScreen::Game);
    assert!(update_session(&mut state, SessionEvent::LogoutTimedOut).is_empty());
}

#[test]
fn trust_refusal_does_not_cancel_a_pending_quit() {
    // Arrange
    let mut state = in_game_state();
    update_session(&mut state, SessionEvent::LogoutRequested(LogoutKind::Quit));

    // Act
    update_session(&mut state, SessionEvent::LogoutRefused);

    // Assert
    assert_eq!(state.pending_logout, Some(LogoutKind::Quit));
}

#[test]
fn logout_timeout_after_the_session_closed_is_ignored() {
    // Arrange
    let mut state = in_game_state();
    update_session(&mut state, SessionEvent::LogoutRequested(LogoutKind::Quit));
    update_session(&mut state, SessionEvent::ConnectionInterrupted);

    // Act
    let effects = update_session(&mut state, SessionEvent::LogoutTimedOut);

    // Assert
    assert!(effects.is_empty());
}

#[test]
fn return_to_login_logout_close_returns_to_login_without_closing_app() {
    // Arrange
    let mut state = in_game_state();
    update_session(
        &mut state,
        SessionEvent::LogoutRequested(LogoutKind::ReturnToLogin),
    );

    // Act
    let effects = update_session(&mut state, SessionEvent::ConnectionInterrupted);

    // Assert
    assert_eq!(
        effects,
        vec![SessionEffect::ForgetLogin {
            token: None,
            revoke: true,
        }]
    );
    assert_eq!(state.screen, SessionScreen::Login);
    assert!(state.status.is_empty());
    assert!(state.pending_logout.is_none());
    assert!(!state.reconnecting());
}

#[test]
fn return_to_login_logout_timeout_disconnects_and_returns_to_login_without_closing_app() {
    // Arrange
    let mut state = in_game_state();
    update_session(
        &mut state,
        SessionEvent::LogoutRequested(LogoutKind::ReturnToLogin),
    );

    // Act
    let effects = update_session(&mut state, SessionEvent::LogoutTimedOut);

    // Assert
    assert_eq!(
        effects,
        vec![
            SessionEffect::Disconnect,
            SessionEffect::ForgetLogin {
                token: None,
                revoke: true,
            },
        ]
    );
    assert_eq!(state.screen, SessionScreen::Login);
    assert!(state.pending_logout.is_none());
}
