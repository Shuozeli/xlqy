//! Multi-threaded background image/sprite frame decoder + bounded Godot
//! `ImageTexture` LRU cache (budget and idle rules: `memory_reclaim`).
//!
//! All PNG/JPEG decompression and multi-layer paper-doll/mount/sprite RGBA
//! compositing happen off the Godot main thread on 4 Rust worker threads.
//! The main thread uploads at most 8 textures (`<= 6 MiB`) per frame into
//! `ImageTexture` handles and evicts idle and least-recently-used off-screen
//! textures so GPU memory stays bounded.

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread;
use std::time::Instant;

use godot::classes::image::Format;
use godot::classes::{Image, ImageTexture};
use godot::obj::Gd;
use godot::prelude::PackedByteArray;

use crate::apk_pack::NativeAssetStore;
use crate::map_view::GroundTiles;
use crate::memory_reclaim::{victims, MemoryWatch, Use};
use crate::package_assets::{registry_path, AssetReference, PackageRequest};

const MAX_UPLOADS_PER_FRAME: usize = 4;
const MAX_UPLOAD_BYTES_PER_FRAME: usize = 2_560 * 1024;
const WORKER_COUNT: usize = 4;

struct DecodedRgba {
    key: String,
    width: u32,
    height: u32,
    pixels: Vec<u8>,
    /// See [`VisibleBox`]; only composed monster, pet and NPC frames need it.
    visible: Option<VisibleBox>,
    /// Tiles of a ground block whose file could not be read.
    missing: Vec<String>,
}

/// The visible pixels of a frame as `[left, top, right, bottom]` in texture
/// pixels (source `TmImgFrame` `OffsetX/OffsetY/Width/Height`).
pub type VisibleBox = [u32; 4];

/// The box of the pixels with any alpha, or `None` for an empty frame.
pub(crate) fn visible_box(pixels: &[u8], width: u32) -> Option<VisibleBox> {
    let mut found: Option<VisibleBox> = None;
    let row_bytes = width as usize * 4;
    if row_bytes == 0 {
        return None;
    }
    for (y, row) in pixels.chunks_exact(row_bytes).enumerate() {
        let opaque = |pixel: &[u8]| pixel[3] != 0;
        let Some(first) = row.chunks_exact(4).position(opaque) else {
            continue;
        };
        let last = row.chunks_exact(4).rposition(opaque).unwrap_or(first);
        let (left, right, y) = (first as u32, last as u32 + 1, y as u32);
        found = Some(found.map_or([left, y, right, y + 1], |b| {
            [b[0].min(left), b[1], b[2].max(right), y + 1]
        }));
    }
    found
}

struct CachedTex {
    tex: Gd<ImageTexture>,
    width: u32,
    height: u32,
    visible: Option<VisibleBox>,
    missing: u32,
    used: Use,
}

pub struct GodotTextureCache {
    store: Arc<NativeAssetStore>,
    req_tx: Sender<String>,
    done_rx: Receiver<Result<DecodedRgba, String>>,
    in_flight: HashSet<String>,
    failed: HashSet<String>,
    /// Prefetch requests sent to the decoder (E2E render report).
    prefetched: u64,
    ready: HashMap<String, CachedTex>,
    vram_bytes: usize,
    tick: u64,
    now: Instant,
    watch: MemoryWatch,
    /// Textures dropped so far (E2E render report).
    reclaimed: u64,
}

/// The tiles of one ground block in one picture. A tile that cannot be read
/// leaves a dark field.
fn decode_ground(store: &NativeAssetStore, key: &str, tiles: &GroundTiles) -> DecodedRgba {
    const TILE: (u32, u32) = (128, 64);
    let (width, height) = (tiles.cols * TILE.0, tiles.rows() * TILE.1);
    let mut ground = image::RgbaImage::new(width, height);
    let mut missing = Vec::new();
    for (col, row, file) in tiles.files() {
        let tile = fallback_relative(&file)
            .and_then(|rel| decode_relative_image(store, &file, &rel).ok())
            .and_then(|tile| image::RgbaImage::from_raw(tile.width, tile.height, tile.pixels));
        let tile = tile.unwrap_or_else(|| {
            missing.push(file);
            image::RgbaImage::from_pixel(TILE.0, TILE.1, image::Rgba([26, 31, 24, 255]))
        });
        let tile = if tile.dimensions() == TILE {
            tile
        } else {
            image::imageops::resize(&tile, TILE.0, TILE.1, image::imageops::FilterType::Triangle)
        };
        let (x, y) = (i64::from(col * TILE.0), i64::from(row * TILE.1));
        image::imageops::replace(&mut ground, &tile, x, y);
    }
    DecodedRgba {
        key: key.to_owned(),
        width,
        height,
        visible: None,
        missing,
        pixels: ground.into_raw(),
    }
}

fn decode_one(store: &NativeAssetStore, key: &str) -> Result<DecodedRgba, String> {
    if let Some(tiles) = GroundTiles::parse(key) {
        return Ok(decode_ground(store, key, &tiles));
    }
    if key.starts_with("xlqy://") {
        let req = PackageRequest::parse(key).map_err(|_| key.to_owned())?;
        return match req {
            PackageRequest::Sprite(k) => {
                let img = k.render_rgba(store).map_err(|_| key.to_owned())?;
                Ok(DecodedRgba {
                    key: key.to_owned(),
                    width: img.width(),
                    height: img.height(),
                    visible: visible_box(img.as_raw(), img.width()),
                    missing: Vec::new(),
                    pixels: img.into_raw(),
                })
            }
            PackageRequest::Player(k) => {
                let img = k.render_rgba(store).map_err(|_| key.to_owned())?;
                Ok(DecodedRgba {
                    key: key.to_owned(),
                    width: img.width(),
                    height: img.height(),
                    visible: None,
                    missing: Vec::new(),
                    pixels: img.into_raw(),
                })
            }
            PackageRequest::Mount(k) => {
                let img = k.render_rgba(store).map_err(|_| key.to_owned())?;
                Ok(DecodedRgba {
                    key: key.to_owned(),
                    width: img.width(),
                    height: img.height(),
                    visible: None,
                    missing: Vec::new(),
                    pixels: img.into_raw(),
                })
            }
            PackageRequest::File(reference) => {
                let rel = crate::package_assets::relative_path(reference).map_err(|_| key.to_owned())?;
                decode_relative_image(store, key, &rel)
            }
        };
    }

    let rel = fallback_relative(key).ok_or_else(|| key.to_owned())?;
    decode_relative_image(store, key, &rel)
}

/// Package-relative path of a plain (non-`xlqy://`) texture key.
///
/// Map objects store the source references `/png/source/image/...` and
/// `/png/source/tile/...`; the exported files live under `img/` and `tiles/`.
/// Those two go through the shared `package_assets::relative_path`; any other
/// `/png/source/...` reference (effect frames such as `png/source/magic/...`)
/// is exported under its own path. This is the Bevy client's
/// `resource_urls::static_image_url`.
fn fallback_relative(key: &str) -> Option<String> {
    if let Some(rest) = key.strip_prefix("/static/") {
        return Some(rest.to_owned());
    }
    if let Some(rest) = key.strip_prefix("assets/") {
        return Some(rest.to_owned());
    }
    if let Some(mapped) = registry_path(key) {
        return Some(mapped.to_owned());
    }
    let source = key.trim_start_matches('/');
    if source.starts_with("png/source/image/") || source.starts_with("png/source/tile/") {
        return crate::package_assets::relative_path(AssetReference::Static(key)).ok();
    }
    Some(source.to_owned())
}

fn decode_relative_image(
    store: &NativeAssetStore,
    cache_key: &str,
    rel: &str,
) -> Result<DecodedRgba, String> {
    let bytes = store.read_relative(rel).map_err(|_| cache_key.to_owned())?;
    let dyn_img = image::load_from_memory(&bytes).map_err(|_| cache_key.to_owned())?;
    let rgba = dyn_img.to_rgba8();
    Ok(DecodedRgba {
        key: cache_key.to_owned(),
        width: rgba.width(),
        height: rgba.height(),
        visible: None,
        missing: Vec::new(),
        pixels: rgba.into_raw(),
    })
}

impl GodotTextureCache {
    pub fn new(store: Arc<NativeAssetStore>) -> Self {
        let (req_tx, req_rx) = mpsc::channel::<String>();
        let (done_tx, done_rx) = mpsc::channel::<Result<DecodedRgba, String>>();
        let shared_rx = Arc::new(std::sync::Mutex::new(req_rx));

        for idx in 0..WORKER_COUNT {
            let rx = Arc::clone(&shared_rx);
            let tx = done_tx.clone();
            let worker_store = Arc::clone(&store);
            let _ = thread::Builder::new()
                .name(format!("xlqy-tex-{idx}"))
                .spawn(move || loop {
                    let next = {
                        let Ok(guard) = rx.lock() else { break };
                        guard.recv()
                    };
                    let Ok(key) = next else { break };
                    let res = decode_one(&worker_store, &key);
                    if tx.send(res).is_err() {
                        break;
                    }
                });
        }

        Self {
            store,
            req_tx,
            done_rx,
            in_flight: HashSet::new(),
            failed: HashSet::new(),
            prefetched: 0,
            ready: HashMap::new(),
            vram_bytes: 0,
            tick: 0,
            now: Instant::now(),
            watch: MemoryWatch::default(),
            reclaimed: 0,
        }
    }

    pub fn store(&self) -> &Arc<NativeAssetStore> {
        &self.store
    }

    pub fn vram_bytes(&self) -> usize {
        self.vram_bytes
    }

    pub fn pump_uploads(&mut self) {
        self.tick = self.tick.wrapping_add(1);
        self.now = Instant::now();
        let mut uploaded_count = 0usize;
        let mut uploaded_bytes = 0usize;

        while uploaded_count < MAX_UPLOADS_PER_FRAME {
            let Ok(item) = self.done_rx.try_recv() else {
                break;
            };
            match item {
                Ok(decoded) => {
                    self.in_flight.remove(&decoded.key);
                    if decoded.width == 0 || decoded.height == 0 {
                        self.failed.insert(decoded.key);
                        continue;
                    }
                    let byte_len = decoded.pixels.len();
                    self.failed.extend(decoded.missing.iter().cloned());
                    let pba = PackedByteArray::from(decoded.pixels.as_slice());
                    if let Some(img) = Image::create_from_data(
                        decoded.width as i32,
                        decoded.height as i32,
                        false,
                        Format::RGBA8,
                        &pba,
                    ) {
                        if let Some(tex) = ImageTexture::create_from_image(&img) {
                            if let Some(old) = self.ready.remove(&decoded.key) {
                                self.vram_bytes = self.vram_bytes.saturating_sub(old.used.bytes);
                            }
                            self.vram_bytes = self.vram_bytes.saturating_add(byte_len);
                            self.ready.insert(
                                decoded.key,
                                CachedTex {
                                    tex,
                                    width: decoded.width,
                                    height: decoded.height,
                                    visible: decoded.visible,
                                    missing: decoded.missing.len() as u32,
                                    used: Use {
                                        bytes: byte_len,
                                        tick: self.tick,
                                        at: self.now,
                                    },
                                },
                            );
                            uploaded_count += 1;
                            uploaded_bytes += byte_len;
                        }
                    }
                    if uploaded_bytes >= MAX_UPLOAD_BYTES_PER_FRAME {
                        break;
                    }
                }
                Err(failed_key) => {
                    self.in_flight.remove(&failed_key);
                    self.failed.insert(failed_key);
                }
            }
        }

        let was_low = self.watch.is_low();
        let sweep = self.watch.due(self.now);
        let budget = self.watch.texture_budget();
        if sweep || self.vram_bytes > budget {
            self.reclaim_to(budget);
        }
        // Once: these are small, and the next frame may need them again.
        if self.watch.is_low() && !was_low {
            self.store.drop_decoded();
        }
    }

    /// Drop the idle textures, then more until the cache fits `budget`.
    /// Textures used on this or the last two frames are on screen and stay.
    fn reclaim_to(&mut self, budget: usize) {
        let uses = self.ready.iter().map(|(key, tex)| (key, tex.used));
        let gone: Vec<String> = victims(uses, budget, self.tick.saturating_sub(2), self.now)
            .into_iter()
            .cloned()
            .collect();
        for key in gone {
            if let Some(removed) = self.ready.remove(&key) {
                self.vram_bytes = self.vram_bytes.saturating_sub(removed.used.bytes);
                self.reclaimed += 1;
            }
        }
    }

    /// The app went to the background: keep only what the last frame showed.
    pub fn reclaim_for_background(&mut self) {
        self.reclaim_to(0);
        self.store.drop_decoded();
    }

    /// The device is short of memory, and textures dropped so far (E2E render
    /// report).
    pub fn reclaim_stats(&self) -> (bool, u64) {
        (self.watch.is_low(), self.reclaimed)
    }

    pub fn get_or_request(&mut self, raw_key: &str) -> Option<(Gd<ImageTexture>, u32, u32)> {
        if raw_key.is_empty() {
            return None;
        }
        if let Some(hit) = self.ready.get_mut(raw_key) {
            hit.used.tick = self.tick;
            hit.used.at = self.now;
            return Some((hit.tex.clone(), hit.width, hit.height));
        }
        if !self.in_flight.contains(raw_key) && !self.failed.contains(raw_key) {
            if self.in_flight.len() < 96 {
                let owned = raw_key.to_owned();
                self.in_flight.insert(owned.clone());
                let _ = self.req_tx.send(owned);
            }
        }
        None
    }

    pub fn prefetch(&mut self, raw_key: &str) {
        if raw_key.is_empty()
            || self.ready.contains_key(raw_key)
            || self.in_flight.contains(raw_key)
            || self.failed.contains(raw_key)
            || self.in_flight.len() >= 72
        {
            return;
        }
        let owned = raw_key.to_owned();
        self.in_flight.insert(owned.clone());
        self.prefetched += 1;
        let _ = self.req_tx.send(owned);
    }

    /// The visible pixels of a loaded monster, pet or NPC frame.
    pub fn visible_box(&self, raw_key: &str) -> Option<VisibleBox> {
        self.ready.get(raw_key).and_then(|hit| hit.visible)
    }

    /// Tiles of a loaded ground block that have no picture.
    pub fn missing_parts(&self, raw_key: &str) -> u32 {
        self.ready.get(raw_key).map_or(0, |hit| hit.missing)
    }

    pub fn is_loaded(&self, raw_key: &str) -> bool {
        self.ready.contains_key(raw_key)
    }

    /// The key was requested and could not be read or decoded.
    pub fn is_failed(&self, raw_key: &str) -> bool {
        self.failed.contains(raw_key)
    }

    pub fn stats(&self) -> (usize, usize, usize) {
        (self.ready.len(), self.in_flight.len(), self.vram_bytes)
    }

    /// Keys that could not be read or decoded, and prefetches sent so far.
    pub fn failure_stats(&self) -> (usize, u64) {
        (self.failed.len(), self.prefetched)
    }

    /// Up to `limit` failed keys, sorted, so a report can name what is missing.
    pub fn failed_keys(&self, limit: usize) -> Vec<String> {
        let mut keys: Vec<String> = self.failed.iter().cloned().collect();
        keys.sort_unstable();
        keys.truncate(limit);
        keys
    }
}

#[cfg(test)]
#[path = "tex_cache_tests.rs"]
mod tests;
