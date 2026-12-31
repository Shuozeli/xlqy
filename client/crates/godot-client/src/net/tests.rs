use super::socket::connect_tcp;
use super::socket::read_wait;
use super::socket::CONNECT_TIMEOUT;
use super::worker::dispatch_game_write;
use super::worker::stall_limit;
use super::worker::LOBBY_STALL_CLOSE;
use super::worker::STALL_CLOSE;
use std::time::Duration;
use std::time::Instant;
use tungstenite::client::IntoClientRequest;

#[test]
fn a_paused_app_reads_less_often_but_well_inside_the_stall_limit() {
    // Arrange
    let active = read_wait(false);

    // Act
    let paused = read_wait(true);

    // Assert
    assert!(paused > active);
    assert!(paused * 10 < STALL_CLOSE);
}

#[test]
fn the_empty_world_of_the_login_screens_does_not_shorten_the_stall_limit() {
    // Arrange: what a button on the creation page leaves in the slot.
    let empty = crate::ui::WorldSnapshot::default();
    let mut entered = crate::ui::WorldSnapshot::default();
    entered.char.name = "测试侠".into();

    // Act
    let limits = [None, Some(&empty), Some(&entered)].map(stall_limit);

    // Assert: above the server's 15 s ping until a character is in.
    assert_eq!(limits, [LOBBY_STALL_CLOSE, LOBBY_STALL_CLOSE, STALL_CLOSE]);
    assert!(LOBBY_STALL_CLOSE > Duration::from_secs(2 * 15));
}

#[test]
fn a_write_that_is_not_whole_frames_is_refused() {
    // Arrange: a length prefix promising more bytes than follow.
    let truncated = [0xFFu8, 0xFF, 0x00];

    // Act
    let accepted = dispatch_game_write(&truncated);

    // Assert
    assert!(!accepted);
}

#[test]
fn an_unresolvable_server_fails_fast_instead_of_hanging() {
    // Arrange: `.invalid` never resolves (RFC 6761).
    let req = "ws://server.invalid:7003/ws".into_client_request().unwrap();

    // Act
    let started = Instant::now();
    let result = connect_tcp(&req);

    // Assert
    assert!(result.is_err());
    assert!(started.elapsed() < CONNECT_TIMEOUT + Duration::from_secs(2));
}
