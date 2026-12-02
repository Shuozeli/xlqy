//! 删除角色, the character-name byte rule and the connect-failure text on
//! the pre-game screens (docs/parity-audit/login-system.md SYS-02/12/14).

use super::*;

fn lobby(names: &[&str]) -> SessionState {
    SessionState {
        screen: SessionScreen::CharacterSelect,
        characters: names
            .iter()
            .map(|name| LobbyCharacter {
                name: (*name).into(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn delete_button_opens_an_empty_name_prompt_for_the_selected_row() {
    // Arrange
    let mut state = lobby(&["甲", "乙"]);

    // Act
    let effects = update_session(&mut state, SessionEvent::OpenCharacterDelete);

    // Assert
    assert!(effects.is_empty());
    assert_eq!(state.delete_prompt.as_deref(), Some(""));
}

#[test]
fn delete_prompt_does_not_open_without_a_character() {
    // Arrange
    let mut state = lobby(&[]);

    // Act
    update_session(&mut state, SessionEvent::OpenCharacterDelete);

    // Assert
    assert_eq!(state.delete_prompt, None);
}

#[test]
fn delete_prompt_text_is_capped_at_eighteen_source_bytes() {
    // Arrange
    let mut state = lobby(&["甲"]);
    update_session(&mut state, SessionEvent::OpenCharacterDelete);

    // Act
    update_session(
        &mut state,
        SessionEvent::EditDeleteCharacterName("一二三四五六七八九十".into()),
    );

    // Assert
    assert_eq!(state.delete_prompt.as_deref(), Some("一二三四五六七八九"));
}

#[test]
fn a_mistyped_name_is_refused_with_the_source_message() {
    // Arrange
    let mut state = lobby(&["旧角色"]);
    update_session(&mut state, SessionEvent::OpenCharacterDelete);
    update_session(&mut state, SessionEvent::EditDeleteCharacterName("旧角".into()));

    // Act
    let effects = update_session(&mut state, SessionEvent::SubmitCharacterDelete);

    // Assert
    assert!(effects.is_empty());
    assert_eq!(state.status, "要删除的角色名称输入错误");
    assert_eq!(state.delete_prompt, None);
    assert_eq!(state.characters.len(), 1);
}

#[test]
fn the_matching_name_sends_the_delete_request() {
    // Arrange
    let mut state = lobby(&["甲", "旧角色"]);
    update_session(&mut state, SessionEvent::SelectCharacter(1));
    update_session(&mut state, SessionEvent::OpenCharacterDelete);
    update_session(&mut state, SessionEvent::EditDeleteCharacterName("旧角色".into()));

    // Act
    let effects = update_session(&mut state, SessionEvent::SubmitCharacterDelete);

    // Assert
    assert_eq!(effects, vec![SessionEffect::DeleteCharacter("旧角色".into())]);
    assert_eq!(state.delete_prompt, None);
}

#[test]
fn a_deleted_row_leaves_the_list_and_the_selection_stays_in_range() {
    // Arrange
    let mut state = lobby(&["甲", "乙"]);
    update_session(&mut state, SessionEvent::SelectCharacter(1));

    // Act
    update_session(&mut state, SessionEvent::CharacterDeleteSucceeded("乙".into()));

    // Assert
    assert_eq!(state.characters.len(), 1);
    assert_eq!(state.characters[0].name, "甲");
    assert_eq!(state.selected, 0);
    assert!(state.status.is_empty());
}

#[test]
fn a_refused_delete_keeps_the_row_and_shows_the_reason() {
    // Arrange
    let mut state = lobby(&["帮众"]);

    // Act
    update_session(
        &mut state,
        SessionEvent::CharacterDeleteFailed("请先退出帮派再删除角色".into()),
    );

    // Assert
    assert_eq!(state.characters.len(), 1);
    assert_eq!(state.status, "请先退出帮派再删除角色");
}

#[test]
fn leaving_the_character_select_screen_closes_the_delete_prompt() {
    // Arrange
    let mut state = lobby(&["甲"]);
    update_session(&mut state, SessionEvent::OpenCharacterDelete);

    // Act
    update_session(&mut state, SessionEvent::BackToLogin);

    // Assert
    assert_eq!(state.delete_prompt, None);
}

fn creating(name: &str) -> SessionState {
    SessionState {
        screen: SessionScreen::CharacterCreate,
        new_character_name: name.into(),
        ..Default::default()
    }
}

#[test]
fn a_space_in_a_new_name_is_an_illegal_character() {
    // Arrange
    let mut state = creating("云 游");

    // Act
    let effects = update_session(&mut state, SessionEvent::SubmitCharacterCreate);

    // Assert
    assert!(effects.is_empty());
    assert_eq!(state.screen, SessionScreen::CharacterCreate);
    assert_eq!(state.status, "角色名称包含非法字符");
}

#[test]
fn a_symbol_in_a_new_name_is_an_illegal_character() {
    // Arrange
    let mut state = creating("hero!");

    // Act
    update_session(&mut state, SessionEvent::SubmitCharacterCreate);

    // Assert
    assert_eq!(state.status, "角色名称包含非法字符");
}

#[test]
fn a_name_of_letters_digits_and_hanzi_is_sent_as_typed() {
    // Arrange
    let mut state = creating("云游ab12");

    // Act
    let effects = update_session(&mut state, SessionEvent::SubmitCharacterCreate);

    // Assert
    assert!(matches!(
        effects.as_slice(),
        [SessionEffect::CreateCharacter { name, .. }] if name == "云游ab12"
    ));
}

#[test]
fn a_failed_login_connection_reports_the_server_as_unreachable() {
    // Arrange
    let mut state = SessionState {
        account: "player".into(),
        password: "secret".into(),
        ..Default::default()
    };
    update_session(&mut state, SessionEvent::SubmitLogin);

    // Act
    update_session(&mut state, SessionEvent::ConnectionInterrupted);

    // Assert
    assert_eq!(state.screen, SessionScreen::Login);
    assert_eq!(state.status, "连接失败，这个服务器可能正在维护中，请稍后再试。");
}
