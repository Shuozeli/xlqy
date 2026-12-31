//! 断线续挂 on the web/phone facade: a running 仙侣助手 starts again after
//! the automatic reconnect, and not after a manual stop or a logout.

use xlqy_app::SessionScreen;
use xlqy_wire::proto::wrapper::xlqy3::proto as p;

use super::*;
use crate::testing::{assistant_snapshot, login_ok, world_snapshot};

const HERO: &str = "网页角色";

fn drain(client: &mut WebClient) -> Vec<Vec<u8>> {
    std::iter::from_fn(|| client.next_outgoing()).collect()
}

fn login_and_enter(client: &mut WebClient) {
    client.on_open();
    client.on_message(&login_ok(&[HERO]));
    if client.session().screen == SessionScreen::CharacterSelect {
        client.dispatch(WebUiEvent::EnterGame);
    }
    client.on_message(&world_snapshot(HERO, p::ClientKind::Web, &[], &[]));
    drain(client);
    while client.next_transport().is_some() {}
}

/// In the world with the assistant status `running`.
fn in_world_with_assistant(running: bool) -> WebClient {
    let mut client = WebClient::new(None);
    client.dispatch(WebUiEvent::EditAccount("webplayer".into()));
    client.dispatch(WebUiEvent::EditPassword("secret".into()));
    client.dispatch(WebUiEvent::SubmitLogin);
    login_and_enter(&mut client);
    client.on_message(&assistant_snapshot(running));
    client.tick(1_000);
    drain(&mut client);
    client
}

/// The socket drops; the backoff elapses and the reconnect re-enters the
/// character; the new session's assistant status (stopped) arrives.
fn drop_and_reconnect(client: &mut WebClient) {
    client.on_close();
    client.tick(1_500);
    assert_eq!(client.next_transport(), Some(TransportAction::Open));
    login_and_enter(client);
    assert_eq!(client.session().screen, SessionScreen::Game);
    client.on_message(&assistant_snapshot(false));
}

/// The `C2sAssistantStart` frames in `frames` as (runtime, config) revisions.
fn starts(frames: &[Vec<u8>]) -> Vec<(u64, u64)> {
    frames
        .iter()
        .filter_map(|frame| {
            let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(frame).ok()?;
            let start = wrapper.msg_as_c2s_assistant_start()?;
            Some((
                start.expected_runtime_revision(),
                start.expected_config_revision(),
            ))
        })
        .collect()
}

#[test]
fn running_assistant_starts_again_after_the_reconnect() {
    // Arrange
    let mut client = in_world_with_assistant(true);
    drop_and_reconnect(&mut client);

    // Act
    client.tick(2_000);
    let first = starts(&drain(&mut client));
    client.tick(2_100);
    let second = starts(&drain(&mut client));

    // Assert: once, with the new session's revisions.
    assert_eq!(first, vec![(3, 2)]);
    assert!(second.is_empty());
}

#[test]
fn resume_waits_for_the_reconnected_assistant_status() {
    // Arrange
    let mut client = in_world_with_assistant(true);
    client.on_close();
    client.tick(1_500);
    client.next_transport();
    login_and_enter(&mut client);

    // Act
    client.tick(2_000);
    let before_status = starts(&drain(&mut client));

    // Assert
    assert!(before_status.is_empty());
    assert_eq!(
        client.assistant_resume.pending_character(),
        Some(HERO)
    );
}

#[test]
fn assistant_stopped_by_hand_does_not_start_after_the_reconnect() {
    // Arrange: running, then stopped by hand, then the link drops.
    let mut client = in_world_with_assistant(true);
    client.on_message(&assistant_snapshot(false));
    drop_and_reconnect(&mut client);

    // Act
    client.tick(2_000);
    let sent = starts(&drain(&mut client));

    // Assert
    assert!(sent.is_empty());
}

#[test]
fn logout_and_login_again_does_not_start_the_assistant() {
    // Arrange
    let mut client = in_world_with_assistant(true);
    client.dispatch(WebUiEvent::Logout);
    client.on_close();
    assert_eq!(client.session().screen, SessionScreen::Login);
    client.dispatch(WebUiEvent::EditPassword("secret".into()));
    client.dispatch(WebUiEvent::SubmitLogin);
    login_and_enter(&mut client);
    client.on_message(&assistant_snapshot(false));

    // Act
    client.tick(2_000);
    let sent = starts(&drain(&mut client));

    // Assert
    assert_eq!(client.session().screen, SessionScreen::Game);
    assert!(sent.is_empty());
}

#[test]
fn a_stop_without_an_answer_is_not_undone_by_the_reconnect() {
    // Arrange: the click goes out, then the link drops.
    let mut client = in_world_with_assistant(true);
    client.assistant_toggle(false);
    let stop = drain(&mut client).len();
    drop_and_reconnect(&mut client);

    // Act
    client.tick(2_000);
    let sent = starts(&drain(&mut client));

    // Assert
    assert_eq!(stop, 1);
    assert!(sent.is_empty());
}
