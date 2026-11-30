use xlqy_app::PlayMode;

/// `play-mode=online|offline`; any other value is unknown.
pub(crate) fn parse_play_mode(value: Option<&str>) -> Option<PlayMode> {
    match value.map(str::trim)? {
        "online" => Some(PlayMode::Online),
        "offline" => Some(PlayMode::Offline),
        _ => None,
    }
}

/// The play mode is only meaningful under the Electron desktop shell, which
/// marks its page with `desktop-shell=electron`.
pub(crate) fn shell_play_mode(
    play_mode: Option<&str>,
    desktop_shell: Option<&str>,
) -> Option<PlayMode> {
    (desktop_shell == Some("electron"))
        .then(|| parse_play_mode(play_mode))
        .flatten()
}
