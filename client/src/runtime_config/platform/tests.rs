use super::{parse_platform, Platform};

#[test]
fn a_page_without_the_shell_flag_is_web() {
    // Arrange
    let inputs = [
        (None, None),
        (None, Some("local")),
        (Some("tauri"), Some("local")),
        (Some(""), None),
    ];

    // Act
    let platforms = inputs.map(|(shell, source)| parse_platform(shell, source));

    // Assert
    assert_eq!(platforms, [Platform::Web; 4]);
}

#[test]
fn the_shell_reads_local_content_unless_it_names_a_remote_source() {
    // Arrange
    let sources = [Some("local"), None, Some("other"), Some("remote")];

    // Act
    let platforms = sources.map(|source| parse_platform(Some("electron"), source));

    // Assert
    assert_eq!(
        platforms,
        [
            Platform::DesktopLocal,
            Platform::DesktopLocal,
            Platform::DesktopLocal,
            Platform::DesktopRemote
        ]
    );
}

#[test]
fn only_desktop_local_content_skips_the_network_semantics() {
    // Arrange
    let platforms = [
        Platform::Web,
        Platform::DesktopLocal,
        Platform::DesktopRemote,
    ];

    // Act
    let local = platforms.map(Platform::local_content);

    // Assert
    assert_eq!(local, [false, true, false]);
}
