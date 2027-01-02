use xlqy_app::SessionScreen;
use xlqy_wire::proto::wrapper::xlqy3::proto as p;

use super::*;
use crate::testing::{kick, login_ok, world_snapshot};

fn logged_in_client() -> WebClient {
    let mut client = WebClient::new(None);
    client.dispatch(WebUiEvent::EditAccount("webplayer".into()));
    client.dispatch(WebUiEvent::EditPassword("secret".into()));
    client.dispatch(WebUiEvent::SubmitLogin);
    client.on_open();
    client.on_message(&login_ok(&["网页角色"]));
    while client.next_outgoing().is_some() {}
    while client.next_transport().is_some() {}
    client
}

fn in_world_client() -> WebClient {
    let mut client = logged_in_client();
    client.dispatch(WebUiEvent::EnterGame);
    client.on_message(&world_snapshot("网页角色", p::ClientKind::Web, &[], &[]));
    while client.next_outgoing().is_some() {}
    client
}

#[test]
fn submit_login_opens_the_socket_and_logs_in_as_the_web_client() {
    // Arrange
    let mut client = WebClient::new(Some("remembered".into()));
    client.dispatch(WebUiEvent::EditPassword("secret".into()));

    // Act
    client.dispatch(WebUiEvent::SubmitLogin);
    let transport = client.next_transport();
    client.on_open();
    let login = client.next_outgoing().expect("login frame");

    // Assert
    assert_eq!(transport, Some(TransportAction::Open));
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&login).unwrap();
    let login = wrapper.msg_as_c2s_login().unwrap();
    assert_eq!(login.account(), Some("remembered"));
    assert_eq!(login.client_kind(), p::ClientKind::Web);
    assert_eq!(login.version(), xlqy_wire::LOGIN_VERSION);
}

#[test]
fn login_result_shows_the_character_list() {
    // Arrange / Act
    let client = logged_in_client();

    // Assert
    assert_eq!(client.session().screen, SessionScreen::CharacterSelect);
    assert_eq!(client.session().characters[0].name, "网页角色");
}

#[test]
fn entering_the_game_selects_the_character_and_waits_for_the_baseline() {
    // Arrange
    let mut client = logged_in_client();

    // Act
    client.dispatch(WebUiEvent::EnterGame);
    let select = client.next_outgoing().expect("select frame");
    client.on_message(&world_snapshot("网页角色", p::ClientKind::Web, &[], &[]));

    // Assert
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&select).unwrap();
    assert_eq!(
        wrapper.msg_as_c2s_select_char().unwrap().name(),
        Some("网页角色")
    );
    assert_eq!(client.session().screen, SessionScreen::Game);
    assert_eq!(client.world().unwrap().char.name, "网页角色");
}

#[test]
fn kick_returns_to_login_closes_the_socket_and_never_reconnects() {
    // Arrange
    let mut client = in_world_client();

    // Act
    client.on_message(&kick("您的帐号已在别处登录"));
    let transport = client.next_transport();
    client.on_close();
    client.tick(60_000);

    // Assert
    assert_eq!(transport, Some(TransportAction::Close));
    assert_eq!(client.next_transport(), None);
    assert_eq!(client.session().screen, SessionScreen::Login);
    assert_eq!(client.session().status, "您的帐号已在别处登录");
    assert!(client.world().is_none());
}

#[test]
fn unexpected_close_in_world_reconnects_after_the_backoff() {
    // Arrange
    let mut client = in_world_client();
    client.tick(1_000);

    // Act
    client.on_close();
    client.tick(1_400);
    let early = client.next_transport();
    client.tick(1_500);
    let due = client.next_transport();

    // Assert
    assert_eq!(early, None);
    assert_eq!(due, Some(TransportAction::Open));
    assert!(client.session().reconnecting());
}

fn resume_token_frame(token: &str) -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let token = b.create_string(token);
    let message = p::S2cResumeToken::create(&mut b, &p::S2cResumeTokenArgs { token: Some(token) });
    let wrapper = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cResumeToken,
            msg: Some(message.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}

#[test]
fn the_web_reconnect_resumes_with_the_token_instead_of_the_password() {
    // Arrange
    let mut client = in_world_client();
    client.on_message(&resume_token_frame("web-token"));
    client.tick(1_000);
    client.on_close();
    client.tick(1_500);
    assert_eq!(client.next_transport(), Some(TransportAction::Open));

    // Act
    client.on_open();
    let login = client.next_outgoing().expect("resume frame");

    // Assert
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&login).unwrap();
    let resume = wrapper.msg_as_c2s_resume().expect("C2sResume, not C2sLogin");
    assert_eq!(resume.token(), Some("web-token"));
    assert_eq!(resume.client_kind(), p::ClientKind::Web);
    assert!(client.session().password.is_empty());
}

#[test]
fn a_stored_login_reopens_the_game_with_its_token() {
    // Arrange
    let mut client = WebClient::new(None);
    let stored = xlqy_app::StoredLogin {
        account: "webplayer".into(),
        character: "网页角色".into(),
        token: xlqy_app::ResumeToken("c".repeat(64)),
    };

    // Act
    let restored = client.restore_login(&stored.encode());
    let transport = client.next_transport();
    client.on_open();
    let login = client.next_outgoing().expect("resume frame");
    client.on_message(&login_ok(&["网页角色"]));
    let select = client.next_outgoing().expect("select frame");

    // Assert
    assert!(restored);
    assert_eq!(transport, Some(TransportAction::Open));
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&login).unwrap();
    assert_eq!(wrapper.msg_as_c2s_resume().unwrap().token(), Some("c".repeat(64).as_str()));
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&select).unwrap();
    assert_eq!(wrapper.msg_as_c2s_select_char().unwrap().name(), Some("网页角色"));
}

#[test]
fn entering_the_game_stores_the_login_and_logging_out_deletes_and_revokes_it() {
    // Arrange
    let mut client = logged_in_client();
    client.on_message(&resume_token_frame(&"d".repeat(64)));
    client.dispatch(WebUiEvent::EnterGame);
    client.on_message(&world_snapshot("网页角色", p::ClientKind::Web, &[], &[]));
    let stored = client.take_login_store().expect("stored login");

    // Act
    client.apply(xlqy_app::SessionEvent::BackToLogin);

    // Assert
    let login = xlqy_app::StoredLogin::decode(&stored).expect("encoded login");
    assert_eq!((login.account.as_str(), login.character.as_str()), ("webplayer", "网页角色"));
    assert!(!stored.contains("secret"), "never the password");
    assert_eq!(client.take_login_store().as_deref(), Some(""));
    let revoke = client.take_revoke_frame().expect("revoke frame");
    let Some(engine_wire::envelope::Envelope::Game(revoke)) = engine_wire::envelope::open(&revoke)
    else {
        panic!("the short socket must use rk1");
    };
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&revoke).unwrap();
    assert_eq!(
        wrapper.msg_as_c2s_revoke_resume().unwrap().token(),
        Some("d".repeat(64).as_str())
    );
}

#[test]
fn malformed_frames_are_dropped_without_changing_the_session() {
    // Arrange
    let mut client = logged_in_client();
    let mut garbage = 8u32.to_le_bytes().to_vec();
    garbage.extend_from_slice(&[0xff; 8]);

    // Act
    client.on_message(&garbage);

    // Assert
    assert_eq!(client.rejected_frames(), 1);
    assert_eq!(client.session().screen, SessionScreen::CharacterSelect);
}

#[test]
fn an_oversized_frame_drops_the_connection() {
    // Arrange
    let mut client = in_world_client();
    // The link allows the engine envelope's few bytes on top of a game frame.
    let largest = crate::frames::MAX_FRAME_BYTES + engine_wire::envelope::MAX_OVERHEAD;
    let prefix = ((largest + 1) as u32).to_le_bytes();

    // Act
    client.on_message(&prefix);

    // Assert
    assert_eq!(client.rejected_frames(), 1);
    assert!(client.session().reconnecting());
}

#[test]
fn keep_alive_ping_is_sent_once_per_interval_in_the_world() {
    // Arrange
    let mut client = in_world_client();
    client.tick(0);

    // Act
    client.tick(PING_INTERVAL_MS - 1);
    let early = client.next_outgoing();
    client.tick(PING_INTERVAL_MS);
    let ping = client.next_outgoing();

    // Assert
    assert_eq!(early, None);
    let ping = ping.expect("ping");
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&ping).unwrap();
    assert_eq!(wrapper.msg_type(), p::AnyC2s::C2sPing);
}

#[test]
fn logout_closes_the_socket_and_clears_the_world() {
    // Arrange
    let mut client = in_world_client();

    // Act
    client.dispatch(WebUiEvent::Logout);
    client.on_close();

    // Assert
    assert_eq!(client.next_transport(), Some(TransportAction::Close));
    assert_eq!(client.session().screen, SessionScreen::Login);
    assert!(client.world().is_none());
    assert!(!client.session().reconnecting());
}

#[test]
fn ui_edits_and_selection_reach_the_shared_session() {
    // Arrange
    let mut client = WebClient::new(Some("  ".into()));

    // Act
    client.dispatch(WebUiEvent::ToggleRemember);
    client.dispatch(WebUiEvent::SelectCharacter(3));
    client.dispatch(WebUiEvent::SubmitLogin);

    // Assert: 记住用户名 starts checked, so one toggle unchecks it.
    assert!(!client.session().remember_account);
    assert_eq!(client.session().status, "请输入游戏账号和密码");
    assert!(client.revision() > 0);
}

#[test]
fn only_a_valid_same_language_catalogue_is_named_at_login() {
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let table = p::S2cCatalogue::create(&mut b, &p::S2cCatalogueArgs::default());
    let wrapper = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cCatalogue,
            msg: Some(table.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    let frame = b.finished_data();
    let mut client = logged_in_client();
    client.on_message(frame);
    let record = client.take_catalogue().unwrap();
    assert!(client.take_catalogue().is_none());
    let hash = |record, locale| {
        let mut next = WebClient::new(None);
        next.set_locale(locale);
        next.restore_catalogue(record);
        next.on_open();
        let sent = next.next_outgoing().unwrap();
        flatbuffers::size_prefixed_root::<p::C2sWrapper>(&sent)
            .unwrap()
            .msg_as_c2s_login()
            .unwrap()
            .catalogue_hash()
    };
    use xlqy_core::i18n::Locale;
    assert_eq!(
        hash(record.clone(), Locale::ZhCn),
        xlqy_wire::catalogue_asset::content_hash(frame)
    );
    assert_eq!(hash(record, Locale::En), 0);
    assert_eq!(hash(vec![0; 16], Locale::ZhCn), 0);
}
