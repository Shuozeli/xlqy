//! Long-play resource census for soak tests (`window.xlqy_resource_probe()`).
//!
//! Test-only observability: counts of everything that could accumulate over
//! hours of play (ECS entities, image assets, egui textures, render-registry
//! maps, platform inboxes, the asset stream). It is installed only on
//! `debug-simulation=1` or `resource-probe=1` pages, is rebuilt at most once
//! per probe call, and is never read back as game data.

use bevy::prelude::*;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};

mod census;
#[cfg(not(target_arch = "wasm32"))]
mod texture_report;

pub(crate) use census::{InboxCensus, ResourceCensus};

/// Set by the JS hook; the next frame rebuilds `LATEST` and clears it.
static REQUESTED: AtomicBool = AtomicBool::new(false);
static LATEST: LazyLock<Mutex<String>> = LazyLock::new(|| Mutex::new("{}".into()));

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) fn request() {
    REQUESTED.store(true, Ordering::Relaxed);
}

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) fn latest() -> String {
    LATEST.lock().unwrap().clone()
}

fn requested() -> bool {
    REQUESTED.load(Ordering::Relaxed)
}

/// Whether this page installs the probe hook.
#[cfg(target_arch = "wasm32")]
pub(crate) fn probe_page() -> bool {
    crate::runtime_config::page_flags::render_report_page()
        || web_sys::window()
            .and_then(|window| window.location().search().ok())
            .is_some_and(|query| {
                query
                    .trim_start_matches('?')
                    .split('&')
                    .any(|part| part == "resource-probe=1")
            })
}

/// Installs `window.xlqy_resource_probe()` on probe pages; the WASM linear
/// memory size is read at call time.
#[cfg(target_arch = "wasm32")]
fn install_browser_hook() {
    use wasm_bindgen::{closure::Closure, JsCast, JsValue};
    let Some(win) = web_sys::window().filter(|_| probe_page()) else {
        return;
    };
    let probe = Closure::<dyn FnMut() -> JsValue>::new(|| {
        request();
        let memory = wasm_bindgen::memory()
            .dyn_into::<js_sys::WebAssembly::Memory>()
            .ok()
            .and_then(|memory| memory.buffer().dyn_into::<js_sys::ArrayBuffer>().ok())
            .map_or(0.0, |buffer| f64::from(buffer.byte_length()));
        JsValue::from_str(&format!(
            "{{\"wasm_memory_bytes\":{memory},\"latest\":{}}}",
            latest()
        ))
    });
    let _ = js_sys::Reflect::set(
        &win,
        &JsValue::from_str("xlqy_resource_probe"),
        probe.as_ref().unchecked_ref(),
    );
    probe.forget();
}

#[derive(Serialize)]
struct Probe<'a> {
    frame: u32,
    #[serde(flatten)]
    census: &'a ResourceCensus,
    registry: crate::game_render::RegistryCensus,
    egui: Option<crate::screen_ui::TextureCensus>,
    inboxes: InboxCensus,
    asset_stream: serde_json::Value,
}

#[allow(clippy::too_many_arguments)]
fn publish(
    entities: Query<Entity>,
    world_visuals: Query<(), With<crate::game_render::WorldVisual>>,
    images: Res<Assets<Image>>,
    layouts: Res<Assets<TextureAtlasLayout>>,
    fonts: Res<Assets<Font>>,
    meshes: Res<Assets<Mesh>>,
    registry: Res<crate::game_render::WorldVisualRegistry>,
    frames: Res<bevy::diagnostic::FrameCount>,
    mut contexts: bevy_egui::EguiContexts,
) {
    REQUESTED.store(false, Ordering::Relaxed);
    let census = ResourceCensus {
        entities: entities.iter().count(),
        world_visuals: world_visuals.iter().count(),
        images: images.len(),
        image_bytes: images
            .iter()
            .map(|(_, image)| image.data.as_ref().map_or(0, Vec::len))
            .sum(),
        atlas_layouts: layouts.len(),
        fonts: fonts.len(),
        meshes: meshes.len(),
    };
    let egui = contexts
        .ctx_mut()
        .ok()
        .map(|context| crate::screen_ui::texture_census(context));
    let asset_stream = serde_json::to_value(crate::net::asset_stream_report())
        .unwrap_or(serde_json::Value::Null);
    let probe = Probe {
        frame: frames.0,
        census: &census,
        registry: registry.census(),
        egui,
        inboxes: InboxCensus::now(),
        asset_stream,
    };
    *LATEST.lock().unwrap() = serde_json::to_string(&probe).unwrap_or_else(|_| "{}".into());
}

pub(crate) struct ResourceProbePlugin;

impl Plugin for ResourceProbePlugin {
    fn build(&self, app: &mut App) {
        #[cfg(target_arch = "wasm32")]
        install_browser_hook();
        #[cfg(not(target_arch = "wasm32"))]
        texture_report::install(app);
        app.add_systems(Last, publish.run_if(requested));
    }
}
