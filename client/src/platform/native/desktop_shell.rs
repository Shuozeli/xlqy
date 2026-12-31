//! Glue between the game and `xlqy-desktop-shell`: what the Electron main
//! process does around the page, started before the engine and ended after
//! the window closed.
//!
//! The scripted test modes (`XLQY_NATIVE_HTTP_BASE`, `XLQY_NATIVE_UNIX_SOCKET`)
//! bring their own server and run without it.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use xlqy_app::PlayMode;
use xlqy_desktop_shell::{
    server_exited, startup_failed, system_is_chinese, window_title, DesktopShell,
    Environment, PlayMode as ShellMode, ShellSettings, StoredValue, TRIAL_NAME,
};

/// Build settings of a package, like Electron's `build_defaults.js`.
const DEFAULT_SERVER_URL: Option<&str> = option_env!("XLQY_DEFAULT_SERVER_URL");
const DATA_NAME: Option<&str> = option_env!("XLQY_DATA_NAME");
const RELEASE: Option<&str> = option_env!("XLQY_RELEASE_VERSION");
/// `offline` in the trial packages: a double click plays 单机版.
const DEFAULT_MODE: Option<&str> = option_env!("XLQY_DEFAULT_MODE");

static SHELL: OnceLock<DesktopShell> = OnceLock::new();
/// The mode the login screen's switch asked for, once the window closed.
static SWITCH_TO: Mutex<Option<PlayMode>> = Mutex::new(None);

fn scripted() -> bool {
    ["XLQY_NATIVE_HTTP_BASE", "XLQY_NATIVE_UNIX_SOCKET"]
        .iter()
        .any(|name| std::env::var_os(name).is_some())
}

/// Hidden automated runs must never block on a message box.
pub(crate) fn window_hidden_by_request() -> bool {
    std::env::var("XLQY_HIDE_WINDOW").is_ok_and(|value| value == "1")
}

/// Prepare this run: slot, log, content, local server. On failure the player
/// is told why and the process ends.
pub(super) fn start() {
    if scripted() || SHELL.get().is_some() {
        return;
    }
    let mut environment = Environment::of_process();
    if let Some(mode) = DEFAULT_MODE {
        environment.set_default("XLQY_MODE", mode);
    }
    let settings = ShellSettings {
        args: std::env::args_os()
            .skip(1)
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect(),
        environment,
        cwd: std::env::current_dir().unwrap_or_default(),
        resources: std::env::current_exe()
            .map(|program| resources_directory(&program))
            .unwrap_or_default(),
        data_name: DATA_NAME.unwrap_or(TRIAL_NAME).into(),
        default_server_url: DEFAULT_SERVER_URL
            .unwrap_or("wss://game.example.com/ws")
            .into(),
        version: version().into(),
        capture_output: true,
    };
    let server_gone = |status: &str| {
        show_error(&server_exited(shell_in_chinese(), status));
        std::process::exit(1);
    };
    match DesktopShell::start(settings, server_gone) {
        Ok(shell) => {
            // Output goes to a log file, not to a terminal.
            std::env::set_var("NO_COLOR", "1");
            let _ = SHELL.set(shell);
            stop_at_process_exit();
            log_panics();
        }
        Err(error) => {
            let message = startup_failed(shell_in_chinese(), &error.0);
            eprintln!("[shell] {message}");
            show_error(&message);
            std::process::exit(1);
        }
    }
}

/// Packaged files: `Contents/Resources` of a macOS app, `resources` next to
/// the program elsewhere (the layout of the Electron packages).
fn resources_directory(program: &Path) -> PathBuf {
    let directory = program.parent().unwrap_or(Path::new("."));
    if directory.ends_with("Contents/MacOS") {
        directory.with_file_name("Resources")
    } else {
        directory.join("resources")
    }
}

/// Cmd+Q ends a macOS process without returning from the event loop.
#[cfg(unix)]
fn stop_at_process_exit() {
    extern "C" fn stop() {
        if let Some(shell) = SHELL.get() {
            shell.stop();
        }
    }
    // SAFETY: registers a plain function that touches only statics.
    unsafe { libc::atexit(stop) };
}

#[cfg(not(unix))]
fn stop_at_process_exit() {}

/// The build aborts on a panic, before the log thread could write what the
/// panic printed; so the panic writes to the log itself.
fn log_panics() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(shell) = SHELL.get() {
            let trace = std::backtrace::Backtrace::force_capture();
            shell.log.write(&format!("[panic] {info}\n{trace}"));
        }
        previous(info);
    }));
}

fn shell_in_chinese() -> bool {
    let chosen = SHELL.get().and_then(|shell| shell.locale.clone());
    chosen
        .or_else(|| std::env::var("XLQY_LOCALE").ok())
        .map_or_else(system_is_chinese, |locale| locale != "en")
}

fn show_error(message: &str) {
    if window_hidden_by_request() {
        return;
    }
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title(window_title(shell_in_chinese(), 0))
        .set_description(message)
        .show();
}

/// After the window closed: save and stop the local server, then start again
/// when the player switched between 联网版 and 单机版.
pub(crate) fn finish() {
    let Some(shell) = SHELL.get() else { return };
    super::disconnect();
    shell.stop();
    if let Some(mode) = SWITCH_TO.lock().unwrap().take() {
        if let Err(error) = shell.relaunch(mode == PlayMode::Offline) {
            eprintln!("[shell] could not start again: {error}");
        }
    }
}

pub(crate) fn play_mode() -> Option<PlayMode> {
    Some(match SHELL.get()?.mode {
        ShellMode::Offline => PlayMode::Offline,
        ShellMode::Online { .. } => PlayMode::Online,
    })
}

/// Remember the switch; true when the game should close now.
pub(crate) fn request_switch(target: PlayMode) -> bool {
    if play_mode().is_none_or(|current| current == target) {
        return false;
    }
    *SWITCH_TO.lock().unwrap() = Some(target);
    true
}

/// `(http base, WebSocket URL)` of this run's server.
pub(super) fn server_addresses() -> Option<(String, String)> {
    let shell = SHELL.get()?;
    Some(match (&shell.mode, &shell.local_server) {
        (ShellMode::Online { ws_url, http_base }, _) => (http_base.clone(), ws_url.clone()),
        (ShellMode::Offline, server) => {
            let port = server.as_ref()?.port();
            (
                format!("http://127.0.0.1:{port}"),
                format!("ws://127.0.0.1:{port}/ws"),
            )
        }
    })
}

pub(super) fn assets_directory() -> Option<PathBuf> {
    Some(SHELL.get()?.content.assets.clone())
}

/// Blocks a connection thread until the local server answers (it starts
/// together with the window). True at once for a remote server.
pub(super) fn wait_for_server() -> bool {
    SHELL
        .get()
        .and_then(|shell| shell.local_server.as_ref())
        .is_none_or(|server| server.wait_ready())
}

/// The launcher's `--locale`, and the system's language.
pub(crate) fn locale_argument() -> Option<String> {
    SHELL.get()?.locale.clone()
}

pub(crate) fn system_language() -> Option<String> {
    SHELL.get()?;
    Some(if system_is_chinese() { "zh" } else { "en" }.to_owned())
}

/// The release this program was built as.
pub(crate) fn version() -> &'static str {
    RELEASE.unwrap_or(env!("CARGO_PKG_VERSION"))
}

pub(crate) fn is_running() -> bool {
    SHELL.get().is_some()
}

pub(crate) fn load(value: StoredValue) -> Option<String> {
    SHELL.get()?.store.load(value)
}

/// Store `text`, or forget the value with `None`.
pub(crate) fn store(value: StoredValue, text: Option<&str>) {
    if let Some(shell) = SHELL.get() {
        shell.store.store(value, text);
    }
}

/// The game window as the Electron shell opens it: 1024x768, black, titled
/// 仙侣奇缘 and numbered from the second window on.
pub(crate) fn prepare_window(window: &mut bevy::window::Window) {
    let Some(shell) = SHELL.get() else { return };
    window.title = window_title(shell_in_chinese(), shell.slot);
    window.resolution = bevy::window::WindowResolution::new(1024, 768);
    window.visible &= !window_hidden_by_request();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packaged_files_are_found_in_both_layouts() {
        // Arrange
        let programs = ["/Games/XLQY.app/Contents/MacOS/xlqy", "/games/XLQY/xlqy"];

        // Act
        let directories = programs.map(|program| resources_directory(Path::new(program)));

        // Assert
        assert_eq!(
            directories,
            [
                "/Games/XLQY.app/Contents/Resources",
                "/games/XLQY/resources"
            ]
            .map(PathBuf::from)
        );
    }

    #[test]
    fn without_a_shell_nothing_is_stored_or_switched() {
        // Arrange: unit tests never start the shell.

        // Act
        store(StoredValue::Account, Some("player"));
        let switched = request_switch(PlayMode::Offline);

        // Assert
        assert_eq!(load(StoredValue::Account), None);
        assert!(!switched);
    }
}
