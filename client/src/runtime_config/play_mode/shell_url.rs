use xlqy_app::PlayMode;

/// The Electron shell's relaunch route, `{origin}/__shell/mode/<target>`.
/// `None` outside the desktop shell, where no handler would answer it.
pub(crate) fn shell_mode_url(
    origin: &str,
    desktop_shell: Option<&str>,
    target: PlayMode,
) -> Option<String> {
    let origin = origin.trim().trim_end_matches('/');
    (desktop_shell == Some("electron") && !origin.is_empty())
        .then(|| format!("{origin}/__shell/mode/{}", target.key()))
}
