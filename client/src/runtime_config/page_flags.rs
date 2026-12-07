//! Page query flags read once at startup (debug simulation clock and the
//! egui component-preview registry).

/// Which outer HUD chrome is active while in-game (`hud=mobile` on the page,
/// or `XLQY_HUD=mobile` natively). All internal `screen_ui` windows stay on
/// the 1:1 centred `SourcePlane` in both modes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HudMode {
    Desktop,
    Mobile,
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn hud_mode() -> HudMode {
    static MODE: std::sync::LazyLock<HudMode> = std::sync::LazyLock::new(|| {
        let mobile = web_sys::window()
            .and_then(|window| window.location().search().ok())
            .is_some_and(|query| {
                query
                    .trim_start_matches('?')
                    .split('&')
                    .any(|part| part == "hud=mobile")
            });
        if mobile {
            HudMode::Mobile
        } else {
            HudMode::Desktop
        }
    });
    *MODE
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn hud_mode() -> HudMode {
    static MODE: std::sync::LazyLock<HudMode> = std::sync::LazyLock::new(|| {
        if std::env::var("XLQY_HUD").ok().as_deref() == Some("mobile") {
            HudMode::Mobile
        } else {
            HudMode::Desktop
        }
    });
    *MODE
}

pub(crate) fn is_mobile_hud() -> bool {
    hud_mode() == HudMode::Mobile
}

/// Bundled local origins (Android `WebViewAssetLoader` and Electron): assets
/// are already on local storage, so neither IndexedDB duplication nor an HTTP
/// asset-download progress bar is needed.
#[cfg(target_arch = "wasm32")]
fn is_bundled_local_origin() -> bool {
    web_sys::window()
        .and_then(|window| window.location().hostname().ok())
        .is_some_and(|host| {
            host.eq_ignore_ascii_case("appassets.androidplatform.net")
                || host.eq_ignore_ascii_case("xlqy.local")
        })
}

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
/// disk cache).
#[cfg(target_arch = "wasm32")]
pub(crate) fn asset_store_enabled() -> bool {
    !is_bundled_local_origin()
        && !web_sys::window()
            .and_then(|window| window.location().search().ok())
            .is_some_and(|query| {
                query
                    .trim_start_matches('?')
                    .split('&')
                    .any(|part| part == "asset-store=off")
            })
}

/// Whether the in-game asset loading bar is drawn (`asset-progress=off`
/// hides it; the Electron shell sets it in bundled mode, where every file is
/// read from local disk and a bar would only flicker).
#[cfg(target_arch = "wasm32")]
pub(crate) fn asset_progress_enabled() -> bool {
    // Read every frame by the progress publisher: parse the page URL once.
    static ENABLED: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
        !is_bundled_local_origin()
            && !web_sys::window()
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
