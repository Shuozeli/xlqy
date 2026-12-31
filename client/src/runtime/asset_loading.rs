//! The in-game asset loading bar's snapshot, handed from the platform's
//! asset stream (web build, Electron remote assets) to the screen UI.
//!
//! The stream publishes one [`ProgressView`] per frame
//! (`platform/web/package_source`); `screen_ui::asset_progress` draws it.
//! Builds that read every file locally never publish, so it stays `None`.
//!
//! Also here, because the asset stream, the world renderer and the screen UI
//! share them: whether the map in view is drawn, and the minimap to load next.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

/// What the bar draws for the current batch of network fetches.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct ProgressView {
    pub in_flight: u32,
    pub finished: u32,
    pub requests: u32,
    pub failed: u32,
    pub received_bytes: u64,
    /// The batch's total size when every fetch in it had a known size.
    pub total_bytes: Option<u64>,
    /// 0..=1: by bytes when the total is known, otherwise by requests.
    pub fraction: f32,
    /// About how long the rest takes at the batch's speed so far; `None`
    /// while that is not known, or only a moment is left.
    pub seconds_left: Option<u32>,
}

/// The latest snapshot (`None`: idle or not shown).
pub(crate) static ASSET_LOADING: Mutex<Option<ProgressView>> = Mutex::new(None);

// Only the browser stream publishes (wasm32); tests exercise it natively.
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
pub(crate) fn publish(view: Option<ProgressView>) {
    *ASSET_LOADING
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = view;
}

pub(crate) fn current() -> Option<ProgressView> {
    *ASSET_LOADING
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Whether the current map's visible ground tiles and on-screen scene objects
/// have finished loading so lower-priority background warmers may proceed.
static VIEWPORT_MAP_READY: AtomicBool = AtomicBool::new(false);

pub(crate) fn is_viewport_map_ready() -> bool {
    VIEWPORT_MAP_READY.load(Ordering::Relaxed)
}

pub(crate) fn set_viewport_map_ready(ready: bool) {
    VIEWPORT_MAP_READY.store(ready, Ordering::Relaxed);
}

/// The minimap image of a likely-next map, until the screen UI takes it.
static MINIMAP_TO_WARM: Mutex<Option<String>> = Mutex::new(None);

/// Ask the screen UI to decode and upload the minimap `uri` before its map
/// is entered (a portal or teleport destination), so it shows on arrival.
pub(crate) fn warm_minimap(uri: String) {
    *MINIMAP_TO_WARM
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(uri);
}

pub(crate) fn take_minimap_to_warm() -> Option<String> {
    MINIMAP_TO_WARM
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .take()
}

/// Megabytes with one decimal, as the bar prints them.
pub fn megabytes(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / (1024.0 * 1024.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_published_snapshot_is_what_the_screen_reads() {
        // Arrange
        let view = ProgressView {
            in_flight: 1,
            finished: 0,
            requests: 1,
            failed: 0,
            received_bytes: 0,
            total_bytes: Some(10),
            fraction: 0.0,
            seconds_left: None,
        };

        // Act
        publish(Some(view));
        let shown = current();
        publish(None);

        // Assert
        assert_eq!(shown, Some(view));
        assert_eq!(current(), None);
    }
}
