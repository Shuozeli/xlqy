//! The game socket inside the engine envelope (engine protocol, stage 4).

use engine_wire::envelope::{is_engine_frame, open, seal, wrap_game, Envelope};
use engine_wire::protocol::SUBPROTOCOL;
use xlqy_app::SessionScreen;
use xlqy_wire::proto::wrapper::xlqy3::proto as p;

use super::*;
use crate::testing::login_ok;

fn opened_client(selected: &str) -> WebClient {
    let mut client = WebClient::new(None);
    client.dispatch(WebUiEvent::EditAccount("webplayer".into()));
    client.dispatch(WebUiEvent::EditPassword("secret".into()));
    client.dispatch(WebUiEvent::SubmitLogin);
    while client.next_transport().is_some() {}
    client.set_socket_protocol(selected);
    client.on_open();
    client
}

#[test]
fn an_agreed_socket_logs_in_inside_the_envelope() {
    // Arrange
    let mut client = opened_client(SUBPROTOCOL);

    // Act
    let login = client.next_outgoing().expect("login frame");
    client.on_message(&wrap_game(login_ok(&["网页角色"])));

    // Assert
    let Some(Envelope::Game(login)) = open(&login) else {
        panic!("not an engine frame");
    };
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&login).unwrap();
    assert_eq!(
        wrapper.msg_as_c2s_login().unwrap().account(),
        Some("webplayer")
    );
    assert_eq!(client.session().screen, SessionScreen::CharacterSelect);
}

#[test]
fn a_socket_without_the_subprotocol_stays_plain() {
    // Arrange
    let mut client = opened_client("");

    // Act
    let login = client.next_outgoing().expect("login frame");
    client.on_message(&login_ok(&["网页角色"]));

    // Assert
    assert!(!is_engine_frame(&login));
    assert_eq!(client.session().screen, SessionScreen::CharacterSelect);
}

#[test]
fn an_engine_ping_is_answered_ahead_of_game_frames() {
    // Arrange
    let mut client = opened_client(SUBPROTOCOL);

    // Act
    client.on_message(&seal(&Envelope::Ping(7)));
    let first = client.next_outgoing().expect("pong");
    let second = client.next_outgoing().expect("login frame");

    // Assert
    assert_eq!(open(&first), Some(Envelope::Pong(7)));
    assert!(matches!(open(&second), Some(Envelope::Game(_))));
}

#[test]
fn a_plain_frame_on_an_agreed_socket_fails_closed() {
    // Arrange
    let mut client = opened_client(SUBPROTOCOL);
    while client.next_outgoing().is_some() {}

    // Act
    client.on_message(&login_ok(&["网页角色"]));

    // Assert
    assert_eq!(client.rejected_frames(), 1);
    assert_ne!(client.session().screen, SessionScreen::CharacterSelect);
}

#[test]
fn a_closed_socket_forgets_the_envelope() {
    // Arrange
    let mut client = opened_client(SUBPROTOCOL);
    client.on_message(&seal(&Envelope::Ping(1)));

    // Act
    client.on_close();

    // Assert: no pong left over, and the next socket starts plain.
    assert_eq!(client.protocol, engine_wire::protocol::Protocol::Plain);
    assert!(client.engine_replies.is_empty());
}
