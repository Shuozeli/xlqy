use super::*;

#[test]
fn the_account_service_is_on_the_server_of_the_game() {
    for (socket, expected) in [
        ("ws://127.0.0.1:19777/ws", Some("http://127.0.0.1:19777")),
        (
            "wss://game.example.com/ws",
            Some("https://game.example.com"),
        ),
        ("", None),
    ] {
        assert_eq!(http_base(socket).as_deref(), expected, "{socket}");
    }
}

#[test]
fn the_form_of_the_phone_registers_without_qq_in_the_single_player_game() {
    // Arrange
    let mut session = xlqy_app::SessionState {
        play_mode: Some(xlqy_app::PlayMode::Offline),
        ..Default::default()
    };

    // Act
    for (field, text) in [(0, "solo1"), (2, "pass1234"), (3, "pass1234")] {
        let event = edited(field, text.into()).expect("a box of the form");
        xlqy_app::update_session(&mut session, event);
    }
    let effects = xlqy_app::update_session(&mut session, xlqy_app::SessionEvent::SubmitRegister);

    // Assert
    assert!(matches!(
        effects.as_slice(),
        [xlqy_app::SessionEffect::Register { account, qq, .. }] if account == "solo1" && qq.is_empty()
    ));
    assert_eq!(view(&session)["sending"], true);
    assert!(edited(4, String::new()).is_none());
}
