//! Page query flags read once at startup (debug simulation clock and the
//! egui component-preview registry).

#[cfg(target_arch = "wasm32")]
pub(crate) fn debug_simulation_requested() -> bool {
    web_sys::window()
        .and_then(|window| window.location().search().ok())
        .is_some_and(|query| {
            query
                .trim_start_matches('?')
                .split('&')
                .any(|part| part == "debug-simulation=1")
        })
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn debug_simulation_requested() -> bool {
    false
}

/// Whether fetched assets persist in IndexedDB (`asset-store=off` disables
/// it; the Electron shell does, since it reads bundled files or keeps its own
/// disk cache). This is only the store switch: whether files are local disk
/// reads is `platform::current()`.
#[cfg(target_arch = "wasm32")]
pub(crate) fn asset_store_enabled() -> bool {
    !web_sys::window()
        .and_then(|window| window.location().search().ok())
        .is_some_and(|query| {
            query
                .trim_start_matches('?')
                .split('&')
                .any(|part| part == "asset-store=off")
        })
}

/// Whether the page reads the launcher's XSF sprite packs
/// (`asset-xsf=on`; the Electron shell sets it when the installed content
/// has `assets/xsf/index.txt`).
#[cfg(target_arch = "wasm32")]
pub(crate) fn asset_xsf_enabled() -> bool {
    web_sys::window()
        .and_then(|window| window.location().search().ok())
        .is_some_and(|query| {
            query
                .trim_start_matches('?')
                .split('&')
                .any(|part| part == "asset-xsf=on")
        })
}

/// The desktop shell's `asset-xsm=on`: ground tiles and map objects come
/// from the launcher's map packs (`package_assets::xsm`; Electron sets it when
/// the local content has `assets/xsm/index.txt`).
#[cfg(target_arch = "wasm32")]
pub(crate) fn asset_xsm_enabled() -> bool {
    web_sys::window()
        .and_then(|window| window.location().search().ok())
        .is_some_and(|query| {
            query
                .trim_start_matches('?')
                .split('&')
                .any(|part| part == "asset-xsm=on")
        })
}

/// Whether the in-game asset loading bar is drawn (`asset-progress=off`
/// hides it; the Electron shell sets it in bundled mode, where every file is
/// read from local disk and a bar would only flicker).
#[cfg(target_arch = "wasm32")]
pub(crate) fn asset_progress_enabled() -> bool {
    // Read every frame by the progress publisher: parse the page URL once.
    static ENABLED: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
        !web_sys::window()
            .and_then(|window| window.location().search().ok())
            .is_some_and(|query| {
                query
                    .trim_start_matches('?')
                    .split('&')
                    .any(|part| part == "asset-progress=off")
            })
    });
    *ENABLED
}

/// Pages whose controllers read `window.xlqy_render()` from the start.
#[cfg(target_arch = "wasm32")]
pub(crate) fn render_report_page() -> bool {
    debug_simulation_requested()
        || web_sys::window()
            .and_then(|window| window.location().search().ok())
            .is_some_and(|query| {
                query
                    .trim_start_matches('?')
                    .split('&')
                    .any(|part| part == "render-report=1")
            })
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn render_report_page() -> bool {
    false
}

/// The egui component registry — names available in the preview harness.
#[cfg(target_arch = "wasm32")]
pub(crate) fn preview_components() -> &'static [&'static str] {
    &[
        "hud",
        "character",
        "inventory",
        "skills",
        "tasks",
        "social",
        "assistant",
        "dialogue",
    ]
}

/// Startup 画面缩放 override in percent, never persisted: `world-zoom=<n>` on
/// the page (or `XLQY_WORLD_ZOOM` natively). Scripted `debug-simulation=1`
/// controllers whose pointer maths predate the zoom get the source 100% view
/// unless they ask for another step.
#[cfg(target_arch = "wasm32")]
pub(crate) fn world_zoom_override() -> Option<u8> {
    let query = web_sys::window().and_then(|window| window.location().search().ok())?;
    let explicit = query
        .trim_start_matches('?')
        .split('&')
        .find_map(|part| part.strip_prefix("world-zoom="))
        .and_then(|value| value.parse().ok());
    explicit.or_else(|| debug_simulation_requested().then_some(100))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn world_zoom_override() -> Option<u8> {
    std::env::var("XLQY_WORLD_ZOOM").ok()?.trim().parse().ok()
}

/// A run-only 界面缩放 percent (`ui-scale=<n>`; never saved). Debug-simulation
/// pages default to the source 100% so browser controllers whose geometry
/// predates the setting never inherit a stored step from the shared profile.
#[cfg(target_arch = "wasm32")]
pub(crate) fn ui_scale_override() -> Option<u8> {
    let query = web_sys::window().and_then(|window| window.location().search().ok())?;
    let explicit = query
        .trim_start_matches('?')
        .split('&')
        .find_map(|part| part.strip_prefix("ui-scale="))
        .and_then(|value| value.parse().ok());
    explicit.or_else(|| debug_simulation_requested().then_some(100))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn ui_scale_override() -> Option<u8> {
    std::env::var("XLQY_UI_SCALE").ok()?.trim().parse().ok()
}
