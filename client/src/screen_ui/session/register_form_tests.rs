use xlqy_app::SessionEvent;

use super::play_mode_tests::LoginHarness;

#[test]
fn the_register_tab_opens_the_form() {
    // Arrange
    let mut screen = LoginHarness::new(None);
    screen.frame(Vec::new());

    // Act
    let events = screen.click("session.login.tab.register");

    // Assert
    assert_eq!(events, [SessionEvent::ShowRegister(true)]);
}

#[test]
fn the_form_is_sent_by_its_button_and_not_while_it_is_on_the_way() {
    // Arrange
    let mut screen = LoginHarness::new(None);
    screen.state.register.open = true;
    screen.frame(Vec::new());

    // Act
    let ready = screen.click("session.login.reg.submit");
    screen.state.register.sending = true;
    let sending = screen.click("session.login.reg.submit");

    // Assert
    assert_eq!(ready, [SessionEvent::SubmitRegister]);
    assert!(sending.is_empty());
}

#[test]
fn only_the_online_game_leads_to_the_website() {
    for (mode, shown) in [
        (None, true),
        (Some(xlqy_app::PlayMode::Online), true),
        (Some(xlqy_app::PlayMode::Offline), false),
    ] {
        // Arrange
        let mut screen = LoginHarness::new(mode);

        // Act
        screen.frame(Vec::new());

        // Assert
        assert_eq!(screen.rect("session.login.portal-link").is_some(), shown);
        assert!(screen.rect("session.login.account").is_some());
    }
}

#[test]
fn only_the_online_game_shows_the_qq_field() {
    for (mode, shown) in [
        (None, true),
        (Some(xlqy_app::PlayMode::Online), true),
        (Some(xlqy_app::PlayMode::Offline), false),
    ] {
        // Arrange
        let mut screen = LoginHarness::new(mode);
        screen.state.register.open = true;

        // Act
        screen.frame(Vec::new());

        // Assert
        assert_eq!(screen.rect("session.login.reg.qq").is_some(), shown);
        assert!(screen.rect("session.login.reg.password2").is_some());
    }
}
