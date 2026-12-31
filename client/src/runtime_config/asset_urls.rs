//! Endpoint and asset URL resolution for the running client: browser page
//! configuration on WASM, the validated package/local server on native.

#[cfg(target_arch = "wasm32")]
use std::sync::LazyLock;

use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageFormatSetting, ImageLoaderSettings};
use bevy::prelude::{AssetServer, Handle, Image};

use crate::runtime_config;

#[cfg(target_arch = "wasm32")]
pub(crate) static RUNTIME_CONFIG: LazyLock<runtime_config::RuntimeConfig> =
    LazyLock::new(runtime_config::from_page);
#[cfg(target_arch = "wasm32")]
pub(crate) fn ws_url() -> &'static str {
    RUNTIME_CONFIG.ws_url.as_str()
}
/// The game server's address for plain requests (empty when it has none).
#[cfg(target_arch = "wasm32")]
pub(crate) fn server_http_base() -> &'static str {
    RUNTIME_CONFIG.server_http_base.as_str()
}
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn server_http_base() -> &'static str {
    crate::net::server_http_base()
}
/// Image URIs are rooted at the package source: the browser build streams
/// every package file on demand through the `xlqy` asset source
/// (`platform/web/package_source`), exactly like a packaged native client.
#[cfg(target_arch = "wasm32")]
pub(crate) fn static_asset_base() -> &'static str {
    "xlqy://static"
}
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn static_asset_base() -> &'static str {
    crate::net::static_asset_base()
}
/// The HTTP origin that serves `assets/` (the page's `asset-base`): what the
/// asset stream fetches from and what HTML audio streams from.
#[cfg(target_arch = "wasm32")]
pub(crate) fn static_origin() -> &'static str {
    RUNTIME_CONFIG.static_asset_base.as_str()
}
/// Mirror origins serving the same tree as `static_origin()` (the page's
/// `xlqy-mirror-bases` meta or `?mirror-bases=`, comma-separated); the asset
/// stream falls back to them when the primary fails
/// (`package_assets::stream::origins`).
#[cfg(target_arch = "wasm32")]
pub(crate) fn mirror_origins() -> &'static [String] {
    static MIRRORS: LazyLock<Vec<String>> = LazyLock::new(|| {
        let search = web_sys::window()
            .and_then(|window| window.location().search().ok())
            .unwrap_or_default();
        let content = runtime_config::query_param(&search, "mirror-bases")
            .or_else(|| runtime_config::meta("xlqy-mirror-bases"));
        crate::package_assets::stream::origins::parse_mirrors(content.as_deref())
    });
    MIRRORS.as_slice()
}
/// An audio file as a URL the browser's media element can stream (media
/// elements cannot read the `xlqy://` package source). Native has no HTML
/// audio output.
#[cfg(target_arch = "wasm32")]
pub(crate) fn media_url(reference: &str) -> String {
    let reference = reference
        .strip_prefix("xlqy://static/")
        .unwrap_or(reference);
    runtime_config::static_image_url(static_origin(), reference)
}
/// A registry asset ID as an image URI: the local package source when one is
/// installed, otherwise the registry file on the static asset origin. An ID
/// missing from the typed registry fails closed instead of asking a server.
pub(crate) fn asset_url(id: &str) -> String {
    if runtime_config::is_v3_static_item_icon(id) {
        return static_asset_url(id);
    }
    if package_assets_enabled() {
        return format!("xlqy://asset/{id}");
    }
    runtime_config::asset_url(static_asset_base(), id)
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn package_assets_enabled() -> bool {
    true
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn package_assets_enabled() -> bool {
    crate::net::package_assets_enabled()
}

/// Runtime image endpoints include registry ids and generated sprite frames,
/// so their URL path does not necessarily have a file extension. Ask Bevy to
/// detect the format from bytes instead of unwrapping a missing extension.
///
/// Runtime images are only drawn; nothing reads their pixels on the CPU (UI
/// and the render report read just the size, which the main-world asset
/// keeps). Render-world usage moves the decoded pixels to the GPU upload and
/// frees them, instead of keeping a CPU copy of every retained tile, frame and
/// sheet: those copies alone grew past 1 GiB in a few minutes of play and the
/// WASM heap, which never shrinks, toward its 4 GiB limit.
pub(crate) fn load_runtime_image(assets: &AssetServer, url: impl Into<String>) -> Handle<Image> {
    assets
        .load_builder()
        .with_settings(|settings: &mut ImageLoaderSettings| {
            settings.format = ImageFormatSetting::Guess;
            settings.asset_usage = RenderAssetUsages::RENDER_WORLD;
        })
        .load(url.into())
}

/// `load_runtime_image` for a picture that a window draws smaller than it is.
pub(crate) fn load_window_image(assets: &AssetServer, url: impl Into<String>) -> Handle<Image> {
    assets
        .load_builder()
        .with_settings(|settings: &mut ImageLoaderSettings| {
            settings.format = ImageFormatSetting::Guess;
            settings.asset_usage = RenderAssetUsages::RENDER_WORLD;
            settings.sampler = bevy::image::ImageSampler::linear();
        })
        .load(url.into())
}
/// Resolve a path from the Canvas static map bundle on the static asset
/// origin's `/assets/*path` mount. Map descriptors already use `assets/...`; source map
/// objects use root-relative `/png/source/...` paths.
pub(crate) fn static_asset_url(reference: &str) -> String {
    if reference.starts_with("xlqy://") {
        // Build-generated UI declarations may already be rooted at the
        // validated package source. Do not prepend that source twice.
        return reference.to_owned();
    }
    if package_assets_enabled() {
        if reference.starts_with("http://") || reference.starts_with("https://") {
            // A packaged client must not quietly fetch third-party HTTP
            // images when a declaration contains an absolute source URL.
            return "xlqy://invalid/external-reference".into();
        }
    }
    runtime_config::static_image_url(static_asset_base(), reference)
}
