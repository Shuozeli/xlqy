//! The in-game asset loading bar's snapshot, handed from the platform's
//! asset stream (web build, Electron remote assets) to the screen UI.
//!
//! The stream publishes one [`ProgressView`] per frame
//! (`platform/web/package_source`); `screen_ui::asset_progress` draws it.
//! Builds that read every file locally never publish, so it stays `None`.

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
