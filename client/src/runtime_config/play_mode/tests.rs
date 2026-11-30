use xlqy_app::PlayMode;

use super::parse::parse_play_mode;
use super::{shell_mode_url, shell_play_mode};

#[test]
fn valid_play_mode_values_parse() {
    // Arrange
    let values = [Some("online"), Some("offline")];

    // Act
    let parsed = values.map(parse_play_mode);

    // Assert
    assert_eq!(parsed, [Some(PlayMode::Online), Some(PlayMode::Offline)]);
}

#[test]
fn invalid_or_missing_play_mode_is_unknown() {
    // Arrange
    let values = [Some("ONLINE"), Some("solo"), Some(""), None];

    // Act
    let parsed = values.map(parse_play_mode);

    // Assert
    assert_eq!(parsed, [None, None, None, None]);
}

#[test]
fn play_mode_is_known_only_under_the_electron_shell() {
    // Arrange
    let mode = Some("offline");

    // Act
    let electron = shell_play_mode(mode, Some("electron"));
    let browser = shell_play_mode(mode, None);
    let other_shell = shell_play_mode(mode, Some("tauri"));

    // Assert
    assert_eq!(electron, Some(PlayMode::Offline));
    assert_eq!(browser, None);
    assert_eq!(other_shell, None);
}

#[test]
fn shell_mode_url_targets_the_electron_mode_route() {
    // Arrange
    let origin = "http://xlqy.local/";

    // Act
    let offline = shell_mode_url(origin, Some("electron"), PlayMode::Offline);
    let online = shell_mode_url(origin, Some("electron"), PlayMode::Online);

    // Assert
    assert_eq!(
        offline.as_deref(),
        Some("http://xlqy.local/__shell/mode/offline")
    );
    assert_eq!(
        online.as_deref(),
        Some("http://xlqy.local/__shell/mode/online")
    );
}

#[test]
fn shell_mode_url_is_unavailable_outside_the_shell_or_without_origin() {
    // Arrange
    let target = PlayMode::Offline;

    // Act
    let browser = shell_mode_url("https://game.example.com", None, target);
    let no_origin = shell_mode_url("", Some("electron"), target);

    // Assert
    assert_eq!(browser, None);
    assert_eq!(no_origin, None);
}

#[test]
fn native_switch_request_is_a_no_op() {
    // Arrange
    let target = PlayMode::Offline;

    // Act
    super::switch_play_mode(target);

    // Assert
    assert_eq!(super::from_page(), None);
}
