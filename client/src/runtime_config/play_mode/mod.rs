//! Desktop-shell play mode (联网版 / 单机版): read from the page query the
//! Electron shell writes, and fulfil the login-screen switch request by
//! navigating to the shell's mode route.

#[cfg(any(target_arch = "wasm32", test))]
mod parse;
#[cfg(any(target_arch = "wasm32", test))]
mod shell_url;

#[cfg(any(target_arch = "wasm32", test))]
pub(crate) use parse::shell_play_mode;
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) use shell_url::shell_mode_url;

/// The play mode the desktop shell launched this page in. `None` in a plain
/// browser tab. A native build asks its own shell.
#[cfg(target_arch = "wasm32")]
pub(crate) fn from_page() -> Option<xlqy_app::PlayMode> {
    let search = web_sys::window()?.location().search().ok()?;
    shell_play_mode(
        super::query_param(&search, "play-mode").as_deref(),
        super::query_param(&search, "desktop-shell").as_deref(),
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn from_page() -> Option<xlqy_app::PlayMode> {
    crate::net::desktop_shell::play_mode()
}

/// Ask the Electron shell to relaunch in `target`; it intercepts the
/// navigation, stops or starts the local server and reloads the window.
/// Returns whether the game must close now (never in a page).
#[cfg(target_arch = "wasm32")]
pub(crate) fn switch_play_mode(target: xlqy_app::PlayMode) -> bool {
    let Some(window) = web_sys::window() else {
        return false;
    };
    let location = window.location();
    let search = location.search().unwrap_or_default();
    let shell = super::query_param(&search, "desktop-shell");
    let origin = location.origin().unwrap_or_default();
    match shell_mode_url(&origin, shell.as_deref(), target) {
        Some(url) => {
            let _ = location.set_href(&url);
        }
        None => web_sys::console::warn_1(&"play-mode switch needs the desktop shell".into()),
    }
    false
}

/// The native game closes, saves, and starts again in `target`
/// (`net::desktop_shell::finish`).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn switch_play_mode(target: xlqy_app::PlayMode) -> bool {
    crate::net::desktop_shell::request_switch(target)
}

#[cfg(test)]
mod tests;
