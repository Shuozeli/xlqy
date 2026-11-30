use xlqy_app::SessionScreen;
use xlqy_wire::proto::wrapper::xlqy3::proto as p;

use super::*;
use crate::projection::{project_app, ScreenView};
use crate::testing::{create_char_result, login_fail, login_ok, world_snapshot};

fn wrapper(frame: &[u8]) -> p::C2sWrapper<'_> {
    flatbuffers::size_prefixed_root::<p::C2sWrapper>(frame).expect("c2s frame")
}

fn credentials(client: &mut WebClient) {
    client.dispatch(WebUiEvent::EditAccount("newweb".into()));
    client.dispatch(WebUiEvent::EditPassword("secret".into()));
}

/// Registered, logged in with no characters, on the 创建角色 screen.
fn creating_client() -> WebClient {
    let mut client = WebClient::new(None);
    credentials(&mut client);
    client.dispatch(WebUiEvent::SubmitRegistration);
    client.on_open();
    client.on_message(&login_ok(&[]));
    client.dispatch(WebUiEvent::OpenCharacterCreate);
    while client.next_outgoing().is_some() {}
    while client.next_transport().is_some() {}
    client
}

#[test]
fn registration_opens_the_socket_and_sends_c2s_register_as_the_web_client() {
    // Arrange
    let mut client = WebClient::new(None);
    credentials(&mut client);

    // Act
    client.dispatch(WebUiEvent::SubmitRegistration);
    let transport = client.next_transport();
    client.on_open();
    let frame = client.next_outgoing().expect("register frame");

    // Assert
    assert_eq!(transport, Some(TransportAction::Open));
    let register = wrapper(&frame).msg_as_c2s_register().expect("C2sRegister");
    assert_eq!(register.account(), Some("newweb"));
    assert_eq!(register.password(), Some("secret"));
    assert_eq!(register.client_kind(), p::ClientKind::Web);
}

#[test]
fn registration_with_an_empty_password_uses_the_shared_message() {
    // Arrange
    let mut client = WebClient::new(None);
    client.dispatch(WebUiEvent::EditAccount("newweb".into()));

    // Act
    client.dispatch(WebUiEvent::SubmitRegistration);

    // Assert
    assert_eq!(client.next_transport(), None);
    assert_eq!(client.session().status, "请输入游戏账号和密码");
    assert!(!client.register_pending);
}

#[test]
fn a_reconnect_after_registration_logs_in() {
    // Arrange
    let mut client = WebClient::new(None);
    credentials(&mut client);
    client.dispatch(WebUiEvent::SubmitRegistration);
    client.on_open();
    client.next_outgoing();
    client.on_close();

    // Act
    client.dispatch(WebUiEvent::SubmitLogin);
    client.on_open();
    let frame = client.next_outgoing().expect("login frame");

    // Assert
    assert_eq!(wrapper(&frame).msg_type(), p::AnyC2s::C2sLogin);
}

#[test]
fn an_existing_account_refusal_returns_to_login_with_the_server_message() {
    // Arrange
    let mut client = WebClient::new(None);
    credentials(&mut client);
    client.dispatch(WebUiEvent::SubmitRegistration);
    client.on_open();

    // Act
    client.on_message(&login_fail("该帐号已经存在"));

    // Assert
    assert_eq!(client.session().screen, SessionScreen::Login);
    assert_eq!(client.session().status, "该帐号已经存在");
}

#[test]
fn the_create_screen_projects_text_choices_and_name_limits() {
    // Arrange
    let client = creating_client();

    // Act
    let view = project_app(&client);

    // Assert
    assert_eq!(view.screen, ScreenView::CharacterCreate);
    let create = view.create.expect("create view");
    let labels: Vec<_> = create
        .professions
        .iter()
        .map(|c| c.label.as_str())
        .collect();
    assert_eq!(labels, ["释家（武士）", "儒家（法师）", "道家（道士）"]);
    assert!(create.professions[0].description.contains("武道"));
    assert_eq!(create.genders.len(), 2);
    assert_eq!((create.profession, create.gender), (0, 0));
    assert_eq!((create.name_min_bytes, create.name_max_bytes), (2, 14));
    assert!(view.can_create_character);
}

#[test]
fn choosing_profession_and_gender_selects_the_source_archetype() {
    // Arrange
    let mut client = creating_client();

    // Act
    client.dispatch(WebUiEvent::ChooseProfession(2));
    client.dispatch(WebUiEvent::ChooseGender(1));
    client.dispatch(WebUiEvent::ChooseProfession(9));
    client.dispatch(WebUiEvent::EditCharacterName("网页道士".into()));

    // Assert
    let create = project_app(&client).create.expect("create view");
    assert_eq!((create.profession, create.gender), (2, 1));
    assert_eq!(create.archetype, "道士女");
    assert_eq!(create.name_bytes, 8);
}

#[test]
fn submitting_sends_c2s_create_char_with_the_source_values() {
    // Arrange
    let mut client = creating_client();
    client.dispatch(WebUiEvent::ChooseProfession(1));
    client.dispatch(WebUiEvent::ChooseGender(1));
    client.dispatch(WebUiEvent::EditCharacterName("网页法师".into()));

    // Act
    client.dispatch(WebUiEvent::SubmitCharacterCreate);
    let frame = client.next_outgoing().expect("create frame");

    // Assert
    let create = wrapper(&frame)
        .msg_as_c2s_create_char()
        .expect("C2sCreateChar");
    assert_eq!(create.name(), Some("网页法师"));
    assert_eq!((create.gender(), create.profession()), (1, 1));
    assert_eq!(client.session().status, "正在创建新的角色，请稍等……");
}

#[test]
fn a_short_name_is_refused_locally_with_the_desktop_message() {
    // Arrange
    let mut client = creating_client();
    client.dispatch(WebUiEvent::EditCharacterName("a".into()));

    // Act
    client.dispatch(WebUiEvent::SubmitCharacterCreate);

    // Assert
    assert_eq!(client.next_outgoing(), None);
    assert_eq!(client.session().status, "角色名称太短");
}

#[test]
fn a_server_name_refusal_stays_on_the_create_screen() {
    // Arrange
    let mut client = creating_client();
    client.dispatch(WebUiEvent::EditCharacterName("网页★".into()));
    client.dispatch(WebUiEvent::SubmitCharacterCreate);

    // Act
    client.on_message(&create_char_result(None, "角色名称不合法"));

    // Assert
    assert_eq!(project_app(&client).screen, ScreenView::CharacterCreate);
    assert_eq!(client.session().status, "角色名称不合法");
}

#[test]
fn a_created_character_enters_the_world_with_its_baseline() {
    // Arrange
    let mut client = creating_client();
    client.dispatch(WebUiEvent::EditCharacterName("网页道士".into()));
    client.dispatch(WebUiEvent::SubmitCharacterCreate);

    // Act
    client.on_message(&create_char_result(Some("网页道士"), ""));
    client.on_message(&world_snapshot("网页道士", p::ClientKind::Web, &[], &[]));

    // Assert
    assert_eq!(client.session().screen, SessionScreen::Game);
    assert_eq!(project_app(&client).screen, ScreenView::InWorld);
    assert_eq!(client.world().unwrap().char.name, "网页道士");
}

#[test]
fn cancel_returns_to_the_character_list() {
    // Arrange
    let mut client = creating_client();

    // Act
    client.dispatch(WebUiEvent::BackToCharacterSelect);

    // Assert
    let view = project_app(&client);
    assert_eq!(view.screen, ScreenView::CharacterSelect);
    assert!(view.create.is_none());
}
