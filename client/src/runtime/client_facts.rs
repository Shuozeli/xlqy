//! What the client knows about itself: version, system, graphics card, frame
//! rate. The 问题反馈 window shows the line and sends it with the text, so
//! that nobody has to ask the player for it.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::OnceLock;
use std::time::Duration;

use bevy::prelude::*;
use bevy::render::renderer::RenderAdapterInfo;
use xlqy_core::UiModel;

/// The frame rate is the mean over this time.
const WINDOW: Duration = Duration::from_secs(2);

static GRAPHICS: OnceLock<String> = OnceLock::new();
static FRAMES_PER_SECOND: AtomicU32 = AtomicU32::new(0);

pub(crate) struct ClientFactsPlugin;

impl Plugin for ClientFactsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(First, (note_graphics.run_if(run_once), note_frame));
    }
}

fn note_graphics(adapter: Option<Res<RenderAdapterInfo>>) {
    if let Some(adapter) = adapter {
        let _ = GRAPHICS.set(format!("{} ({:?})", adapter.name, adapter.backend));
    }
}

/// Frames counted since the last mean.
#[derive(Default)]
struct Counted {
    frames: u32,
    time: Duration,
}

impl Counted {
    /// Count a frame that took `delta`; the mean once [`WINDOW`] is full.
    fn frame(&mut self, delta: Duration) -> Option<u32> {
        self.frames += 1;
        self.time += delta;
        (self.time >= WINDOW).then(|| {
            let counted = std::mem::take(self);
            (counted.frames as f32 / counted.time.as_secs_f32()).round() as u32
        })
    }
}

fn note_frame(time: Res<Time<Real>>, mut counted: Local<Counted>) {
    if let Some(mean) = counted.frame(time.delta()) {
        FRAMES_PER_SECOND.store(mean, Ordering::Relaxed);
    }
}

#[cfg(target_arch = "wasm32")]
fn program() -> String {
    let kind = if crate::runtime_config::platform::current().local_content() { "desktop" } else { "web" };
    let release = crate::runtime_config::meta("xlqy-sentry-release").unwrap_or_else(|| env!("CARGO_PKG_VERSION").into());
    let system = web_sys::window().and_then(|window| window.navigator().user_agent().ok()).unwrap_or_default();
    format!("{kind} {release} · {system}")
}

#[cfg(not(target_arch = "wasm32"))]
fn program() -> String {
    let version = crate::net::desktop_shell::version();
    format!("native {version} · {} {}", std::env::consts::OS, std::env::consts::ARCH)
}

/// One line for the operator, with the window's size in pixels.
pub(crate) fn describe(model: &UiModel, size: (u32, u32)) -> String {
    let graphics = GRAPHICS.get().map_or("?", String::as_str);
    let rate = FRAMES_PER_SECOND.load(Ordering::Relaxed);
    let settings = &model.settings;
    format!(
        "{} · {graphics} · {rate} fps · {}x{} · {} · zoom {}% · ui {}%",
        program(),
        size.0,
        size.1,
        settings.art.name(),
        settings.world_zoom.percent(),
        settings.ui_scale.percent(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frame_rate_is_the_mean_of_two_seconds() {
        // Arrange
        let mut counted = Counted::default();

        // Act
        let means: Vec<u32> = (0..100).filter_map(|_| counted.frame(Duration::from_millis(40))).collect();

        // Assert
        assert_eq!(means, [25, 25]);
    }

    #[test]
    fn the_line_names_the_picture_settings_and_the_size() {
        // Arrange
        let mut model = UiModel::default();
        model.settings.world_zoom = xlqy_core::system_settings::WorldZoom::Full;

        // Act
        let line = describe(&model, (1280, 800));

        // Assert
        assert!(line.ends_with("1280x800 · original · zoom 100% · ui 100%"), "{line}");
    }
}
