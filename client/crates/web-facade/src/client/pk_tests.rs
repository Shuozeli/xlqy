//! Web PK menu, PK status and the PK-mode exit countdown.

use flatbuffers::FlatBufferBuilder;
use xlqy_app::SessionScreen;
use xlqy_wire::proto::wrapper::xlqy3::proto as p;

use super::*;
use crate::testing::{finish, login_ok, world_snapshot};

fn in_world() -> WebClient {
    let mut client = WebClient::new(None);
    client.dispatch(WebUiEvent::EditAccount("webplayer".into()));
    client.dispatch(WebUiEvent::EditPassword("secret".into()));
    client.dispatch(WebUiEvent::SubmitLogin);
    client.on_open();
    client.on_message(&login_ok(&["网页角色"]));
    client.dispatch(WebUiEvent::EnterGame);
    client.on_message(&world_snapshot("网页角色", p::ClientKind::Web, &[], &[]));
    while client.next_outgoing().is_some() {}
    while client.next_transport().is_some() {}
    client
}

fn pk_update(pk: i32, honor: i32) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let msg = p::S2cPkUpdate::create(
        &mut b,
        &p::S2cPkUpdateArgs {
            pk,
            honor,
            fame: 0,
            feud_lock_remaining_ms: 0,
            is_red: honor >= 1,
        },
    );
    finish(b, p::AnyS2c::S2cPkUpdate, msg.as_union_value())
}

fn map_pk_mode(pk_mode: u8) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let map_id = b.create_string("杭州城");
    let msg = p::S2cMapPkMode::create(
        &mut b,
        &p::S2cMapPkModeArgs {
            map_id: Some(map_id),
            pk_mode,
        },
    );
    finish(b, p::AnyS2c::S2cMapPkMode, msg.as_union_value())
}

fn sent_pk_modes(client: &mut WebClient) -> Vec<i32> {
    let mut modes = Vec::new();
    while let Some(frame) = client.next_outgoing() {
        let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&frame).unwrap();
        if let Some(request) = wrapper.msg_as_c2s_set_pk_mode() {
            modes.push(request.mode());
        }
    }
    modes
}

#[test]
fn pk_menu_sends_the_mode_then_refuses_a_second_switch_within_three_minutes() {
    // Arrange
    let mut client = in_world();
    client.tick(1_000);

    // Act
    client.dispatch(WebUiEvent::Game(GameEvent::SetPkMode(1)));
    let first = sent_pk_modes(&mut client);
    client.on_message(&pk_update(1, 0));
    client.tick(60_000);
    client.dispatch(WebUiEvent::Game(GameEvent::SetPkMode(0)));
    let second = sent_pk_modes(&mut client);

    // Assert
    assert_eq!(first, [1]);
    assert!(second.is_empty());
    assert_eq!(
        client.game().notices().last(),
        Some("切换一次PK模式最少间隔3分钟")
    );
}

#[test]
fn sheet_shows_the_pk_mode_value_and_tier() {
    // Arrange
    let mut client = in_world();

    // Act
    client.on_message(&pk_update(2, 30));
    let sheet = crate::projection::project_app(&client).sheet.expect("sheet");

    // Assert
    assert_eq!(
        (sheet.pk_mode, sheet.pk_mode_label.as_str(), sheet.pk_value, sheet.pk_tier.as_str()),
        (2, "仇杀", 30, "红名")
    );
}

#[test]
fn logout_in_a_pk_mode_outside_town_counts_down_then_returns_to_login() {
    // Arrange
    let mut client = in_world();
    client.on_message(&pk_update(1, 0));
    client.on_message(&map_pk_mode(1));
    client.tick(10_000);

    // Act
    client.dispatch(WebUiEvent::Logout);
    let delayed = client.session().screen;
    let first = client.game().logout_countdown();
    for second in 1..=6 {
        client.tick(10_000 + second * 1_000);
    }

    // Assert
    assert_eq!(delayed, SessionScreen::Game);
    assert_eq!(first, Some(6));
    assert_ne!(client.session().screen, SessionScreen::Game);
}

#[test]
fn cancel_stops_the_logout_countdown() {
    // Arrange
    let mut client = in_world();
    client.on_message(&pk_update(1, 0));
    client.on_message(&map_pk_mode(2));
    client.dispatch(WebUiEvent::Logout);

    // Act
    client.dispatch(WebUiEvent::Game(GameEvent::CancelLogout));
    client.tick(60_000);

    // Assert
    assert_eq!(client.game().logout_countdown(), None);
    assert_eq!(client.session().screen, SessionScreen::Game);
    assert_eq!(client.game().notices().last(), Some("你取消了退出游戏"));
}

#[test]
fn logout_in_town_leaves_at_once() {
    // Arrange
    let mut client = in_world();
    client.on_message(&pk_update(1, 0));

    // Act
    client.dispatch(WebUiEvent::Logout);

    // Assert
    assert_ne!(client.session().screen, SessionScreen::Game);
}
