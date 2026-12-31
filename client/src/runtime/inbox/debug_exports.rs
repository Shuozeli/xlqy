//! Test/debug observation strings exported through `window.xlqy_*` hooks.
//! They are never read back as game data.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};

/// Whether this page reads `window.xlqy_render()`. Building the report
/// serializes the whole rendered scene every frame, so it runs only on
/// debug-simulation / `render-report=1` pages or after the first read
/// (test controllers poll it; production players never call it).
static RENDER_REPORT_REQUESTED: LazyLock<AtomicBool> =
    LazyLock::new(|| AtomicBool::new(crate::runtime_config::page_flags::render_report_page()));

/// Called from the `window.xlqy_render()` hook on the first read.
#[cfg(any(target_arch = "wasm32", feature = "stage"))]
pub(crate) fn request_render_report() {
    RENDER_REPORT_REQUESTED.store(true, Ordering::Relaxed);
}

/// Called from `window.xlqy_map_timeline(true)`: timing runs stop the
/// per-frame report so it does not weigh on the frames they measure.
#[cfg(any(target_arch = "wasm32", feature = "stage"))]
pub(crate) fn stop_render_report() {
    RENDER_REPORT_REQUESTED.store(false, Ordering::Relaxed);
}

/// Bevy run condition for `publish_render_report`.
pub(crate) fn render_report_requested() -> bool {
    RENDER_REPORT_REQUESTED.load(Ordering::Relaxed)
}

/// A per-frame test export that is built only for pages that read it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TestExport {
    /// `window.xlqy_ui_state()`
    UiState,
    /// `window.xlqy_ui_text()`
    UiText,
    /// `window.xlqy_session_state()`
    SessionState,
}

/// Like the render report: each export starts on for debug-simulation /
/// `render-report=1` pages and otherwise turns on at its first read. A first
/// read on any other page returns the initial value; controllers poll.
static EXPORTS_REQUESTED: LazyLock<[AtomicBool; 3]> = LazyLock::new(|| {
    let on = crate::runtime_config::page_flags::render_report_page();
    [AtomicBool::new(on), AtomicBool::new(on), AtomicBool::new(on)]
});

fn export_slot(export: TestExport) -> &'static AtomicBool {
    &EXPORTS_REQUESTED[export as usize]
}

/// Called from the export's `window.xlqy_*` hook on every read.
#[cfg(any(target_arch = "wasm32", feature = "stage", test))]
pub(crate) fn request_export(export: TestExport) {
    export_slot(export).store(true, Ordering::Relaxed);
}

/// Whether this frame must rebuild `export`.
pub(crate) fn export_requested(export: TestExport) -> bool {
    export_slot(export).load(Ordering::Relaxed)
}

/// latest state JSON, exposed to the console via window.xlqy_state()
#[cfg(target_arch = "wasm32")]
pub(crate) static SNAPSHOT: LazyLock<Mutex<String>> =
    LazyLock::new(|| Mutex::new("{}".to_string()));
/// structured report of what the renderer actually drew last frame, exposed via
/// window.xlqy_render() — the basis for declarative (no-screenshot) verification.
pub(crate) static RENDER: LazyLock<Mutex<String>> = LazyLock::new(|| Mutex::new("{}".to_string()));
/// serialized `UiModel` for headless inspection (`xlqy_ui_state()`).
pub(crate) static UI_STATE: LazyLock<Mutex<String>> =
    LazyLock::new(|| Mutex::new("{}".to_string()));
/// the readable TEXT render of the whole UI (`xlqy_ui_text()`) — the declarative
/// "command-line version" of the game screen.
pub(crate) static UI_TEXT: LazyLock<Mutex<String>> = LazyLock::new(|| Mutex::new(String::new()));
/// Test-only observability for the canvas-only login/character screens.
pub(crate) static SESSION_STATE: LazyLock<Mutex<String>> =
    LazyLock::new(|| Mutex::new("{}".into()));


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exports_stay_off_until_their_first_read() {
        // Arrange: a production page (no debug-simulation / render-report).
        let before = export_requested(TestExport::UiText);

        // Act
        request_export(TestExport::UiText);

        // Assert: only the read export turns on.
        assert!(!before);
        assert!(export_requested(TestExport::UiText));
        assert!(!export_requested(TestExport::SessionState));
    }
}
