//! Engine plugin settings that keep Bevy's start-up notices about features
//! this client never uses out of the page console and `xlqy.log`.

use bevy::app::PluginGroupBuilder;
use bevy::asset::io::web::WebAssetPlugin;
use bevy::image::{ImageFilterMode, ImagePlugin, ImageSamplerDescriptor};
use bevy::log::{LogPlugin, DEFAULT_FILTER};

#[cfg(not(target_arch = "wasm32"))]
mod threads;

/// WebGL2 lacks the storage-buffer and downlevel features that order-
/// independent transparency and background motion vectors need, so Bevy
/// skips both plugins and warns on every start. The 2D client draws neither
/// pass; only their errors are kept.
#[cfg(target_arch = "wasm32")]
const UNUSED_RENDER_FEATURE_NOTICES: &str =
    "bevy_core_pipeline::oit=error,bevy_core_pipeline::prepass::background_motion_vectors=error";
#[cfg(not(target_arch = "wasm32"))]
const UNUSED_RENDER_FEATURE_NOTICES: &str = "";

/// The engine default filter plus [`UNUSED_RENDER_FEATURE_NOTICES`].
pub(crate) fn log_filter() -> String {
    if UNUSED_RENDER_FEATURE_NOTICES.is_empty() {
        DEFAULT_FILTER.to_owned()
    } else {
        format!("{DEFAULT_FILTER},{UNUSED_RENDER_FEATURE_NOTICES}")
    }
}

/// Apply the client's engine settings to `DefaultPlugins`.
///
/// `WebAssetPlugin` warns at start that remote URLs must be trusted. Every
/// image URL the client loads comes from the typed package registry (external
/// references resolve to `xlqy://invalid/...`), which is the check it asks
/// for, so its notice is silenced.
pub(crate) fn configure(plugins: PluginGroupBuilder) -> PluginGroupBuilder {
    #[cfg(all(feature = "stage", not(target_arch = "wasm32")))]
    let plugins = crate::net::stage::without_window(plugins);
    #[cfg(not(target_arch = "wasm32"))]
    let plugins = threads::one_for_the_game(plugins);
    small_gpu_memory_blocks(plugins)
        .set(LogPlugin {
            filter: log_filter(),
            ..Default::default()
        })
        .set(WebAssetPlugin {
            silence_startup_warning: true,
        })
        .set(ImagePlugin {
            default_sampler: pixel_art_sampler(),
        })
        // Last: its panic hook wraps the engine's (see runtime/crash_report).
        .add(crate::runtime::crash_report::CrashReportPlugin)
}

/// Native wgpu suballocates textures from GPU memory blocks and keeps a
/// block once allocated. With its default 128-256 MiB blocks, cropped frames
/// freed nothing on Windows DX12; 8-64 MiB blocks (`MemoryUsage`) return it
/// (docs/design/original-image-pipeline.md). WebGL2 has no such allocator.
#[cfg(not(target_arch = "wasm32"))]
fn small_gpu_memory_blocks(plugins: PluginGroupBuilder) -> PluginGroupBuilder {
    use bevy::render::settings::{MemoryHints, WgpuSettings};
    plugins.set(bevy::render::RenderPlugin {
        render_creation: WgpuSettings {
            memory_hints: MemoryHints::MemoryUsage,
            ..Default::default()
        }
        .into(),
        ..Default::default()
    })
}

#[cfg(target_arch = "wasm32")]
fn small_gpu_memory_blocks(plugins: PluginGroupBuilder) -> PluginGroupBuilder {
    plugins
}

/// The default sampler of every world image (map tiles, actor and effect
/// frames, overhead text).
///
/// The original draws its 8-bit art 1:1 into an 800x600 framebuffer. Modern
/// windows draw the same art at non-integer scale factors
/// (`window / 800 x devicePixelRatio x 画面缩放`, e.g. 1.12, 1.4, 1.75) while
/// scrolling at fractional sub-pixel positions at 60-120 Hz. Under `Nearest`
/// magnification, every map texel oscillates between 1 and 2 device pixels
/// wide as the camera moves, causing full-screen pixel crawl / moiré shimmer
/// and motion sickness. Bilinear filtering (`Linear` for both magnification
/// and minification) keeps scrolling visually smooth across all window sizes
/// and zoom levels without affecting crisp egui HUD/bitmap text.
pub(crate) fn pixel_art_sampler() -> ImageSamplerDescriptor {
    ImageSamplerDescriptor {
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        ..ImageSamplerDescriptor::default()
    }
}

/// Texture bytes uploaded to the GPU per frame. Streamed tiles and sheets
/// that arrive together otherwise upload in one frame (a visible hitch while
/// walking); the rest waits for the next frame. Bevy always uploads at least
/// one texture per frame, so an oversized image still makes progress.
pub(crate) const UPLOAD_BYTES_PER_FRAME: usize = 24 * 1024 * 1024;

/// The per-frame GPU upload budget resource.
pub(crate) fn upload_budget() -> bevy::render::render_asset::RenderAssetBytesPerFrame {
    bevy::render::render_asset::RenderAssetBytesPerFrame::new(UPLOAD_BYTES_PER_FRAME)
}

#[cfg(test)]
mod tests;
