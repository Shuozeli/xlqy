//! Browser/Electron `xlqy` Bevy asset source.
//!
//! A request names a package frame or file (`xlqy://generated/...`,
//! `xlqy://sheet/...`, `xlqy://static/...`, `xlqy://asset/...`). The reader
//! resolves the package files it needs, reads them (the desktop shell's
//! local content through its preload bridge, `local_content`; otherwise the
//! static asset origin `{asset-base}/assets/{path}`, a CDN on the web), and runs the shared renderer under a 4 ms
//! per-frame budget (`budget::run`) with event-driven waiters so loading never
//! freezes the browser main thread.

pub mod budget;
pub mod egui_loader;
mod fetch;
mod local_content;
mod map;
mod native_decode;
mod packed;
mod startup;
mod store;
pub mod stream;
mod stream_io;
mod xsb;
mod xsf;
mod xsm;

pub use map::{fetch_map, prefetch_map};

use std::future::Future;
use std::io;
use std::path::Path;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};

use bevy::app::App;
use bevy::asset::io::{AssetReader, AssetReaderError, AssetSourceBuilder, PathStream, VecReader};
use bevy::asset::AssetApp;

use budget::Lane;
use crate::package_assets::build_budget::DECODE_STEP_PIXELS;
use crate::package_assets::frames::{declared_rgba_bytes, raw, DecodedSheet, SheetDecoder};
use crate::package_assets::sheet_cache::SheetCache;
use crate::package_assets::stream::stats::{FramePath, StaticLoad};
use crate::package_assets::stream::waiters::KeyedWaiters;
use crate::package_assets::{relative_path, MemoryPackage, PackageRequest, RequestError};

const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";
const JPEG_MAGIC: &[u8] = b"\xff\xd8\xff";

/// Decoded sheets kept for generated frames in the browser build.
const SHEET_CACHE_BYTES: usize = 96 * 1024 * 1024;

#[derive(Default)]
struct DecodingState {
    active: std::collections::HashSet<String>,
    waiters: KeyedWaiters,
}

struct WebPackageReader {
    sheets: Arc<Mutex<SheetCache>>,
    /// Sheets some future is decoding now; others suspend via `KeyedWaiters`
    /// instead of spinning timers or decoding the same sheet twice.
    decoding: Arc<Mutex<DecodingState>>,
}

struct DecodeWait<'a> {
    decoding: &'a Arc<Mutex<DecodingState>>,
    relative: &'a str,
}

impl Future for DecodeWait<'_> {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        let mut decoding = self.decoding.lock().unwrap();
        if !decoding.active.contains(self.relative) {
            return Poll::Ready(());
        }
        decoding.waiters.push(self.relative, cx.waker().clone());
        Poll::Pending
    }
}

fn map_error(path: &Path, error: RequestError) -> AssetReaderError {
    match error {
        RequestError::NotFound => AssetReaderError::NotFound(path.to_path_buf()),
        RequestError::Invalid(reason) => AssetReaderError::Io(io::Error::other(reason).into()),
    }
}

impl WebPackageReader {
    async fn load(&self, uri: &str) -> Result<Vec<u8>, RequestError> {
        let request = PackageRequest::parse(uri)?;
        let started = budget::now_ms();
        // Sheets the desktop launcher converted to XSF sprite packs: read
        // just the cells this request crops, unless every sheet is already
        // decoded in the cache. Any miss keeps the PNG path below.
        if !self.all_sheets_cached(&request) {
            if let Some(bytes) = xsf::load(&request).await {
                if request.is_generated() {
                    record_frame(FramePath::Xsf, budget::now_ms() - started);
                }
                return Ok(bytes);
            }
        }
        // Map images (ground tiles, map objects) the desktop launcher
        // stored pre-decoded: one pack per directory, zstd only.
        if !request.is_generated() {
            if let Some(bytes) = self.load_from_map_pack(&request, started).await {
                return Ok(bytes);
            }
        }
        let mut streamed = false;
        let mut parts = LoadParts::default();
        let result = self.load_from_files(&request, &mut streamed, &mut parts).await;
        if request.is_generated() && result.is_ok() {
            let path = if streamed { FramePath::Streamed } else { FramePath::Sheet };
            record_frame(path, budget::now_ms() - started);
        } else if result.is_ok() {
            record_static(StaticLoad {
                total_us: ms_to_us(budget::now_ms() - started),
                fetch_us: ms_to_us(parts.fetch_ms),
                decode_us: ms_to_us(parts.decode_ms),
                from_map_pack: false,
            });
        }
        result
    }

    /// A static image from the launcher's map packs (`xsm`), or `None`.
    async fn load_from_map_pack(&self, request: &PackageRequest<'_>, started: f64) -> Option<Vec<u8>> {
        let [reference] = request.required().ok()?[..] else {
            return None;
        };
        let relative = relative_path(reference).ok()?;
        let (bytes, fetch_ms) = xsm::load(&relative).await?;
        let total_ms = budget::now_ms() - started;
        record_static(StaticLoad {
            total_us: ms_to_us(total_ms),
            fetch_us: ms_to_us(fetch_ms),
            decode_us: ms_to_us(total_ms - fetch_ms),
            from_map_pack: true,
        });
        Some(bytes)
    }

    /// The PNG path: fetch the package files and render from them.
    /// `streamed` is set when a sheet was too large to decode and cache.
    async fn load_from_files(
        &self,
        request: &PackageRequest<'_>,
        streamed: &mut bool,
        parts: &mut LoadParts,
    ) -> Result<Vec<u8>, RequestError> {
        let mut files = MemoryPackage::default();
        for reference in request.required()? {
            let relative = relative_path(reference)?;
            if files.contains(&relative) {
                continue;
            }
            if request.is_generated() {
                let cached = self.sheets.lock().unwrap().get(&relative);
                if let Some(sheet) = cached {
                    files.insert_sheet(relative.clone(), sheet);
                    files.insert(relative, Arc::new(Vec::new()))?;
                    continue;
                }
            }
            let fetch_started = budget::now_ms();
            let bytes = stream::file(&relative).await?;
            parts.fetch_ms += budget::now_ms() - fetch_started;
            if request.is_generated() {
                match self.decode_sheet(&relative, &bytes).await? {
                    Some(sheet) => files.insert_sheet(relative.clone(), sheet),
                    None => *streamed = true,
                }
            }
            files.insert(relative, bytes)?;
        }
        // Composing one frame from decoded sheets is a short memory copy;
        // it still waits for frame budget so a burst spreads over frames.
        let lane = if request.is_generated() { Lane::Frames } else { Lane::Images };
        let bytes = budget::run_in(lane, || request.render_image(&files)).await?;
        if request.is_generated() {
            return Ok(bytes);
        }
        let decode_started = budget::now_ms();
        let decoded = if bytes.starts_with(PNG_MAGIC) {
            Self::decode_static_png(bytes).await
        } else if bytes.starts_with(JPEG_MAGIC) {
            Self::decode_static_jpeg(bytes).await
        } else {
            bytes
        };
        parts.decode_ms += budget::now_ms() - decode_started;
        Ok(decoded)
    }

    /// Whether a generated request's sheets are all in the decoded-sheet
    /// cache (a memory copy beats fetching and decoding cells).
    fn all_sheets_cached(&self, request: &PackageRequest<'_>) -> bool {
        if !request.is_generated() {
            return false;
        }
        let Ok(references) = request.required() else {
            return false;
        };
        let cache = self.sheets.lock().unwrap();
        references
            .into_iter()
            .all(|reference| relative_path(reference).is_ok_and(|relative| cache.contains(&relative)))
    }

    /// Decode a static package PNG (map tile, scene object, UI image) using
    /// the browser's multi-threaded native decoder first, falling back to
    /// budgeted pure-Rust row stepping when unsupported or oversized.
    async fn decode_static_png(bytes: Vec<u8>) -> Vec<u8> {
        match Self::decode_png_raw(&bytes).await {
            Some(decoded) => decoded,
            None => bytes,
        }
    }

    /// A PNG as an in-process raw frame (`frames::raw`): native worker
    /// first, budgeted pure-Rust rows otherwise; `None` when neither can.
    async fn decode_png_raw(bytes: &[u8]) -> Option<Vec<u8>> {
        if let Some((width, height, rgba)) = native_decode::decode_rgba(bytes, "image/png", Lane::Images).await {
            return Some(raw::encode_rgba(width, height, &rgba));
        }
        let mut decoder = budget::run_in(Lane::Images, || SheetDecoder::new(bytes)).await.ok()?;
        while !budget::run_in(Lane::Images, || decoder.step(DECODE_STEP_PIXELS)).await.ok()? {}
        let sheet = decoder.finish().ok()?;
        Some(budget::run_in(Lane::Images, || sheet.raw_frame()).await)
    }

    /// Decode a static package JPEG (map overview, minimap, background) using
    /// the browser's multi-threaded native decoder first, falling back to
    /// budgeted pure-Rust decoding if needed.
    async fn decode_static_jpeg(bytes: Vec<u8>) -> Vec<u8> {
        if let Some((width, height, rgba)) = native_decode::decode_rgba(&bytes, "image/jpeg", Lane::Images).await {
            return raw::encode_rgba(width, height, &rgba);
        }
        budget::run_in(Lane::Images, || {
            let Ok(decoded) = image::load_from_memory(&bytes) else {
                return bytes;
            };
            let rgba = decoded.to_rgba8();
            raw::encode(&rgba)
        })
        .await
    }

    /// Decode a sheet into the shared cache in budgeted row steps. Oversized
    /// sheets return `None` and are streamed by the renderer.
    async fn decode_sheet(
        &self,
        relative: &str,
        bytes: &[u8],
    ) -> Result<Option<Arc<DecodedSheet>>, RequestError> {
        let admitted =
            declared_rgba_bytes(bytes).is_some_and(|size| self.sheets.lock().unwrap().admits(size));
        if !admitted {
            return Ok(None);
        }
        loop {
            if let Some(sheet) = self.sheets.lock().unwrap().get(relative) {
                return Ok(Some(sheet));
            }
            let acquired = self.decoding.lock().unwrap().active.insert(relative.to_owned());
            if acquired {
                break;
            }
            DecodeWait {
                decoding: &self.decoding,
                relative,
            }
            .await;
        }
        let decoded = self.decode_owned(relative, bytes).await;
        {
            let mut decoding = self.decoding.lock().unwrap();
            decoding.active.remove(relative);
            decoding.waiters.wake_key(relative);
        }
        decoded.map(Some)
    }

    async fn decode_owned(
        &self,
        relative: &str,
        bytes: &[u8],
    ) -> Result<Arc<DecodedSheet>, RequestError> {
        let sheet = if let Some((w, h, rgba)) = native_decode::decode_rgba(bytes, "image/png", Lane::Frames).await {
            if let Some(sheet) = DecodedSheet::from_rgba(w, h, rgba) {
                Arc::new(sheet)
            } else {
                return Err(RequestError::Invalid("decoded sheet size mismatch".into()));
            }
        } else {
            let mut decoder = budget::run(|| SheetDecoder::new(bytes))
                .await
                .map_err(RequestError::Invalid)?;
            while !budget::run(|| decoder.step(DECODE_STEP_PIXELS))
                .await
                .map_err(RequestError::Invalid)?
            {}
            Arc::new(decoder.finish().map_err(RequestError::Invalid)?)
        };
        self.sheets
            .lock()
            .unwrap()
            .insert(relative.to_owned(), Arc::clone(&sheet));
        Ok(sheet)
    }
}

impl AssetReader for WebPackageReader {
    async fn read<'a>(&'a self, path: &'a Path) -> Result<VecReader, AssetReaderError> {
        let path_text = path.to_str().ok_or_else(|| {
            AssetReaderError::Io(io::Error::other("non-UTF-8 package path").into())
        })?;
        let uri = format!("xlqy://{path_text}");
        let bytes = self
            .load(&uri)
            .await
            .map_err(|error| map_error(path, error))?;
        Ok(VecReader::new(bytes))
    }

    async fn read_meta<'a>(&'a self, path: &'a Path) -> Result<VecReader, AssetReaderError> {
        Err(AssetReaderError::NotFound(path.to_path_buf()))
    }

    async fn read_directory<'a>(
        &'a self,
        path: &'a Path,
    ) -> Result<Box<PathStream>, AssetReaderError> {
        Err(AssetReaderError::NotFound(path.to_path_buf()))
    }

    async fn is_directory<'a>(&'a self, _path: &'a Path) -> Result<bool, AssetReaderError> {
        Ok(false)
    }
}

/// The browser's non-blocking `xlqy://` egui image loader.
pub fn install_package_egui_loader(context: &bevy_egui::egui::Context) -> std::io::Result<()> {
    egui_loader::install(context);
    Ok(())
}

/// Asset stream counters for the render report (`asset_stream`).
pub fn asset_stream_report() -> Option<crate::package_assets::stream::stats::StreamReport> {
    Some(stream::report())
}

/// A package file (`xlqy://static/...` or `xlqy://asset/...`) read through
/// the stream and exposed as an object URL for a media element. The caller
/// revokes it. `None` when the file cannot be loaded.
pub async fn object_url(uri: &str) -> Option<String> {
    let reference = crate::package_assets::AssetReference::from_package_uri(uri).ok()?;
    let bytes = stream::file(&relative_path(reference).ok()?).await.ok()?;
    let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(bytes.as_slice()));
    let blob = web_sys::Blob::new_with_u8_array_sequence(&parts).ok()?;
    web_sys::Url::create_object_url_with_blob(&blob).ok()
}

/// Call before installing Bevy's `AssetPlugin` (`DefaultPlugins` includes it).
pub fn register_package_asset_source(app: &mut App) {
    let sheets = Arc::new(Mutex::new(SheetCache::new(SHEET_CACHE_BYTES)));
    let decoding = Arc::new(Mutex::new(DecodingState::default()));
    app.register_asset_source(
        "xlqy",
        AssetSourceBuilder::new(move || {
            Box::new(WebPackageReader {
                sheets: Arc::clone(&sheets),
                decoding: Arc::clone(&decoding),
            })
        }),
    );
    app.add_plugins(crate::runtime_config::frame_image_loader::FrameImagePlugin);
    app.add_systems(bevy::app::First, budget::begin_frame);
    app.add_systems(bevy::app::Last, startup::first_frame);
    app.add_systems(bevy::app::First, publish_progress);
    stream::warm_up();
    xsf::start();
    xsm::start();
}

/// Where a static image's load time went (`StaticLoad`).
#[derive(Default)]
struct LoadParts {
    fetch_ms: f64,
    decode_ms: f64,
}

fn ms_to_us(ms: f64) -> u64 {
    (ms.max(0.0) * 1000.0) as u64
}

/// Count one static image load (`asset_stream` in the report).
pub(crate) fn record_static(load: StaticLoad) {
    stream::state().stats.record_static(load);
}

/// Count one generated frame's load time (`asset_stream` in the report).
fn record_frame(path: FramePath, ms: f64) {
    stream::state().stats.record_frame(path, (ms.max(0.0) * 1000.0) as u64);
}

/// Hands this frame's loading bar snapshot to the screen UI (`None`: hidden).
fn publish_progress() {
    crate::runtime::asset_loading::publish(stream::progress());
}
