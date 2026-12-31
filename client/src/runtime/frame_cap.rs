//! 帧率上限 (frame cap): how many frames a second the game draws.
//!
//! - Browser and Electron (the WASM build): Bevy's event loop draws one frame
//!   per `requestAnimationFrame` callback, i.e. once per display refresh. The
//!   page's `requestAnimationFrame` is wrapped (`client/web/frame_driver.js`)
//!   so that, under a cap, queued callbacks run only on every k-th refresh,
//!   with k the whole number of refreshes closest to the cap's frame time
//!   (60 Hz screen, 30 cap: every 2nd refresh; 120 Hz, 60 cap: every 2nd;
//!   144 Hz, 60 cap: every 2nd, so 72 frames). Frames therefore stay on
//!   refresh boundaries and evenly spaced; a timer-driven limiter would drift
//!   against the refresh and alternate long and short frames. A frame that
//!   ran late is never held back further. The same wrapper drives the hidden
//!   desktop window's ticks (`window_idle`).
//! - Native: the same rule, by holding a frame back until the swap chain can
//!   only show it on the k-th refresh (`platform/native/window_state`).
//!
//! The game never draws more than 60 frames a second: there is no uncapped
//! choice, and any other request (0, 120, ...) is treated as 60.
//!
//! `window.xlqy_frame_cap(fps)` sets the cap for this page only (1-60); the
//! frame-pacing probe (`tools/perf/frame_pacing.mjs`) uses it.

use xlqy_core::system_settings::FrameCap;

/// The cap last handed to the page.
#[derive(Default)]
pub(crate) struct Applied {
    last: Option<FrameCap>,
}

/// Bevy system: apply the 系统设置 帧率上限 whenever it changes.
pub(crate) fn apply_setting(
    model: bevy::prelude::Res<crate::ui::UiRes>,
    mut applied: bevy::prelude::Local<Applied>,
) {
    sync(model.0.settings.frame_cap, &mut applied);
}

/// Apply `cap` once each time the player's setting changes.
pub(crate) fn sync(cap: FrameCap, applied: &mut Applied) {
    if applied.last == Some(cap) {
        return;
    }
    applied.last = Some(cap);
    #[cfg(target_arch = "wasm32")]
    web::xlqy_set_frame_cap(u32::from(cap.fps()));
    #[cfg(not(target_arch = "wasm32"))]
    crate::net::window_state::set_frame_cap(u32::from(cap.fps()));
}

#[cfg(target_arch = "wasm32")]
mod web {
    use wasm_bindgen::prelude::wasm_bindgen;

    #[wasm_bindgen(module = "/web/frame_driver.js")]
    extern "C" {
        pub(super) fn xlqy_set_frame_cap(fps: u32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cap_is_applied_once_per_change() {
        // Arrange
        let mut applied = Applied::default();

        // Act
        sync(FrameCap::Sixty, &mut applied);
        let first = applied.last;
        sync(FrameCap::Sixty, &mut applied);
        sync(FrameCap::Thirty, &mut applied);

        // Assert
        assert_eq!(first, Some(FrameCap::Sixty));
        assert_eq!(applied.last, Some(FrameCap::Thirty));
    }
}
