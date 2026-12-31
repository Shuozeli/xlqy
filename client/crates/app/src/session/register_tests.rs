use super::*;

fn filled() -> SessionState {
    let mut state = SessionState::default();
    update_session(&mut state, SessionEvent::ShowRegister(true));
    for (field, value) in [
        (RegisterField::Account, " hero01 "),
        (RegisterField::Qq, "123456"),
        (RegisterField::Password, "secret1"),
        (RegisterField::PasswordAgain, "secret1"),
    ] {
        update_session(&mut state, SessionEvent::EditRegister(field, value.into()));
    }
    state
}

#[test]
fn a_filled_form_is_sent_once() {
    // Arrange
    let mut state = filled();

    // Act
    let first = update_session(&mut state, SessionEvent::SubmitRegister);
    let second = update_session(&mut state, SessionEvent::SubmitRegister);

    // Assert
    assert_eq!(
        first,
        [SessionEffect::Register {
            account: "hero01".into(),
            qq: "123456".into(),
            password: "secret1".into(),
        }]
    );
    assert!(second.is_empty());
}

#[test]
fn a_mistake_is_named_and_nothing_is_sent() {
    for (field, value, reason) in [
        (RegisterField::Account, "ab", "账号长度"),
        (RegisterField::Qq, "012345", "QQ"),
        (RegisterField::Qq, "12a45", "QQ"),
        (RegisterField::Password, "short", "密码长度"),
        (RegisterField::PasswordAgain, "other12", "不一致"),
    ] {
        // Arrange
        let mut state = filled();
        update_session(&mut state, SessionEvent::EditRegister(field, value.into()));

        // Act
        let effects = update_session(&mut state, SessionEvent::SubmitRegister);

        // Assert
        let note = state.register.note.unwrap();
        assert!(effects.is_empty(), "{field:?}");
        assert!(!note.good && note.text.contains(reason), "{note:?}");
    }
}

#[test]
fn a_new_account_is_filled_into_the_login_fields() {
    // Arrange
    let mut state = filled();
    update_session(&mut state, SessionEvent::SubmitRegister);

    // Act
    update_session(&mut state, SessionEvent::RegisterAnswered(Ok("好".into())));

    // Assert
    assert_eq!(
        (state.account.as_str(), state.password.as_str()),
        ("hero01", "secret1")
    );
    assert!(!state.register.open && state.register.password.is_empty());
    assert_eq!(state.register.note.unwrap().text, "好");
}

#[test]
fn a_refusal_keeps_the_form_to_try_again() {
    // Arrange
    let mut state = filled();
    update_session(&mut state, SessionEvent::SubmitRegister);

    // Act
    update_session(
        &mut state,
        SessionEvent::RegisterAnswered(Err("账号已存在".into())),
    );
    let again = update_session(&mut state, SessionEvent::SubmitRegister);

    // Assert
    assert!(state.register.open);
    assert_eq!(again.len(), 1);
}

#[test]
fn the_password_is_not_in_the_debug_text() {
    // Arrange
    let state = filled();

    // Act
    let text = format!("{:?}", state.register);

    // Assert
    assert!(!text.contains("secret1"), "{text}");
}

#[test]
fn the_offline_game_asks_for_no_qq_number() {
    // Arrange
    let mut state = filled();
    state.play_mode = Some(PlayMode::Offline);
    update_session(
        &mut state,
        SessionEvent::EditRegister(RegisterField::Qq, String::new()),
    );

    // Act
    let effects = update_session(&mut state, SessionEvent::SubmitRegister);

    // Assert
    assert_eq!(
        effects,
        [SessionEffect::Register {
            account: "hero01".into(),
            qq: String::new(),
            password: "secret1".into(),
        }]
    );
}

#[test]
fn a_website_that_does_not_open_is_said_on_the_login_screen_only() {
    // Arrange
    let reason = || SessionEvent::WebsiteNotOpened("官网打不开".into());
    let mut login = SessionState {
        status: "你要登录的帐号密码有误".into(),
        ..Default::default()
    };
    let mut later = SessionState {
        screen: SessionScreen::CharacterSelect,
        ..Default::default()
    };

    // Act
    update_session(&mut login, reason());
    update_session(&mut later, reason());

    // Assert
    let note = login.register.note.expect("a note");
    assert_eq!((note.good, note.text.as_str()), (false, "官网打不开"));
    assert!(login.status.is_empty());
    assert_eq!(later.register.note, None);
}
