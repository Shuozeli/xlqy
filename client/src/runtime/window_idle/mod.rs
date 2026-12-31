//! A minimised or hidden desktop window: the game goes on, nothing is drawn
//! and nothing sounds. Players run several clients at once, and a minimised
//! one used to render and play music at full rate (docs/desktop-minimised.md).
//!
//! The Electron shell reports the window's state over the preload bridge
//! (desktop/electron/window_hidden.js); `client/web/frame_driver.js` then runs
//! Bevy's update on a 40 ms timer, the original game's tick, instead of
//! animation frames. Each update still reads the socket, moves the owner,
//! sends and times everything. What this module switches off:
//!
//! - Bevy's render sub-app, so nothing is extracted, prepared or submitted to
//!   the GPU (`render_gate`);
//! - the egui pass;
//! - every system that only prepares the picture (`run_if(drawn)`).
//!
//! Asset events wait until the window is shown: the render app would
//! otherwise miss the images that finish loading meanwhile.
//!
//! Queues that are filled by server events and drained by drawing must be
//! drained by a `run_if(undrawn)` system instead, or they grow for hours and
//! burst when the window is restored.
//!
//! The native client asks the system itself and ticks on the same 40 ms timer
//! (`platform/native/window_state`).
//!
//! A browser page never reports hidden: switching tabs changes nothing.

mod render_gate;
#[cfg(test)]
mod tests;

use bevy::prelude::*;

/// Updates drawn after startup even when the window starts minimised: the
/// GPU pipelines and fonts are ready before the first restore.
const WARM_UP_UPDATES: u32 = 50;

/// Whether this update draws, decided once at the start of the update.
#[derive(Resource, Default)]
pub(crate) struct WindowIdle {
    hidden: bool,
    drawn_updates: u32,
}

impl WindowIdle {
    /// Start an update with the window's current state.
    fn begin_update(&mut self, hidden: bool) {
        self.hidden = hidden;
        if self.draws() {
            self.drawn_updates = self.drawn_updates.saturating_add(1);
        }
    }

    /// The window is minimised or hidden: no music and no effects.
    pub(crate) fn silent(&self) -> bool {
        self.hidden
    }

    /// This update's picture is wanted.
    pub(crate) fn draws(&self) -> bool {
        !self.hidden || self.drawn_updates < WARM_UP_UPDATES
    }
}

/// Run condition of systems that only prepare the picture. True without the
/// plugin (tests that build one system set).
pub(crate) fn drawn(idle: Option<Res<WindowIdle>>) -> bool {
    idle.is_none_or(|idle| idle.draws())
}

/// Run condition of systems that stand in for the drawing ones.
pub(crate) fn undrawn(idle: Option<Res<WindowIdle>>) -> bool {
    !drawn(idle)
}

/// Add after `DefaultPlugins` and the egui plugin.
pub(crate) struct WindowIdlePlugin;

impl Plugin for WindowIdlePlugin {
    fn build(&self, app: &mut App) {
        #[cfg(target_arch = "wasm32")]
        web::xlqy_frame_driver_install();
        #[cfg(not(target_arch = "wasm32"))]
        crate::net::window_state::install(app);
        app.init_resource::<WindowIdle>()
            .add_systems(First, begin_update)
            .add_systems(Update, expire_lost_paths.run_if(undrawn));
        gate_engine_sets(app);
        render_gate::install(app);
    }
}

/// Engine systems that only serve the picture.
fn gate_engine_sets(app: &mut App) {
    use bevy::asset::AssetEventSystems;
    use bevy_egui::{EguiPostUpdateSet, EguiPreUpdateSet};

    // egui keeps reading input, so no key or modifier sticks; it just does
    // not lay out or paint.
    app.configure_sets(PreUpdate, EguiPreUpdateSet::BeginPass.run_if(drawn))
        .configure_sets(
            PostUpdate,
            (
                EguiPostUpdateSet::EndPass.run_if(drawn),
                EguiPostUpdateSet::ProcessOutput.run_if(drawn),
                EguiPostUpdateSet::PostProcessOutput.run_if(drawn),
                AssetEventSystems.run_if(drawn),
            ),
        );
}

#[cfg(target_arch = "wasm32")]
fn begin_update(mut idle: ResMut<WindowIdle>) {
    let hidden = web::xlqy_window_hidden();
    idle.bypass_change_detection().begin_update(hidden);
}

#[cfg(not(target_arch = "wasm32"))]
fn begin_update(main_thread: bevy::ecs::system::NonSendMarker, mut idle: ResMut<WindowIdle>) {
    let hidden = crate::net::window_state::hidden(&main_thread);
    idle.bypass_change_detection().begin_update(hidden);
}

/// The HUD's connection banner polls this every drawn frame, which is also
/// what expires a path request whose reply was lost (`path_correlation`).
fn expire_lost_paths() {
    let _ = crate::net::conn_display();
}

#[cfg(target_arch = "wasm32")]
mod web {
    use wasm_bindgen::prelude::wasm_bindgen;

    #[wasm_bindgen(module = "/web/frame_driver.js")]
    extern "C" {
        pub(super) fn xlqy_frame_driver_install();
        pub(super) fn xlqy_window_hidden() -> bool;
    }
}
