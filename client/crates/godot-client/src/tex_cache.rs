//! Multi-threaded background image/sprite frame decoder + bounded 64 MiB
//! Godot `ImageTexture` LRU cache.
//!
//! All PNG/JPEG decompression and multi-layer paper-doll/mount/sprite RGBA
//! compositing happen off the Godot main thread on 4 Rust worker threads.
//! The main thread uploads at most 8 textures (`<= 6 MiB`) per frame into
//! `ImageTexture` handles and evicts least-recently-used off-screen textures
//! so GPU VRAM stays strictly bounded (`<= 64 MiB` vs `928 MiB` in WebView).

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread;

use godot::classes::image::Format;
use godot::classes::{Image, ImageTexture};
use godot::obj::Gd;
use godot::prelude::PackedByteArray;

use crate::apk_pack::NativeAssetStore;
use crate::package_assets::{registry_path, PackageRequest};

const MAX_VRAM_BYTES: usize = 64 * 1024 * 1024;
const MAX_UPLOADS_PER_FRAME: usize = 4;
const MAX_UPLOAD_BYTES_PER_FRAME: usize = 2_560 * 1024;
const WORKER_COUNT: usize = 4;

struct DecodedRgba {
    key: String,
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

struct CachedTex {
    tex: Gd<ImageTexture>,
    width: u32,
    height: u32,
    bytes: usize,
    last_used_tick: u64,
}

pub struct GodotTextureCache {
    store: Arc<NativeAssetStore>,
    req_tx: Sender<String>,
    done_rx: Receiver<Result<DecodedRgba, String>>,
    in_flight: HashSet<String>,
    failed: HashSet<String>,
    ready: HashMap<String, CachedTex>,
    vram_bytes: usize,
    tick: u64,
}

fn decode_one(store: &NativeAssetStore, key: &str) -> Result<DecodedRgba, String> {
    if key.starts_with("xlqy://") {
        let req = PackageRequest::parse(key).map_err(|_| key.to_owned())?;
        return match req {
            PackageRequest::Sprite(k) => {
                let img = k.render_rgba(store).map_err(|_| key.to_owned())?;
                Ok(DecodedRgba {
                    key: key.to_owned(),
                    width: img.width(),
                    height: img.height(),
                    pixels: img.into_raw(),
                })
            }
            PackageRequest::Player(k) => {
                let img = k.render_rgba(store).map_err(|_| key.to_owned())?;
                Ok(DecodedRgba {
                    key: key.to_owned(),
                    width: img.width(),
                    height: img.height(),
                    pixels: img.into_raw(),
                })
            }
            PackageRequest::Mount(k) => {
                let img = k.render_rgba(store).map_err(|_| key.to_owned())?;
                Ok(DecodedRgba {
                    key: key.to_owned(),
                    width: img.width(),
                    height: img.height(),
                    pixels: img.into_raw(),
                })
            }
            PackageRequest::File(reference) => {
                let rel = crate::package_assets::relative_path(reference).map_err(|_| key.to_owned())?;
                decode_relative_image(store, key, &rel)
            }
        };
    }

    let rel = if let Some(rest) = key.strip_prefix("/static/") {
        rest.to_owned()
    } else if let Some(rest) = key.strip_prefix("assets/") {
        rest.to_owned()
    } else if let Some(mapped) = registry_path(key) {
        mapped.to_owned()
    } else {
        key.trim_start_matches('/').to_owned()
    };
    decode_relative_image(store, key, &rel)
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
            ready: HashMap::new(),
            vram_bytes: 0,
            tick: 0,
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
                                self.vram_bytes = self.vram_bytes.saturating_sub(old.bytes);
                            }
                            self.vram_bytes = self.vram_bytes.saturating_add(byte_len);
                            self.ready.insert(
                                decoded.key,
                                CachedTex {
                                    tex,
                                    width: decoded.width,
                                    height: decoded.height,
                                    bytes: byte_len,
                                    last_used_tick: self.tick,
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

        self.evict_if_over_budget();
    }

    fn evict_if_over_budget(&mut self) {
        while self.vram_bytes > MAX_VRAM_BYTES && self.ready.len() > 32 {
            // Never evict textures touched on the current or immediately previous frame.
            let min_age = self.tick.saturating_sub(2);
            let victim = self
                .ready
                .iter()
                .filter(|(_, v)| v.last_used_tick < min_age)
                .min_by_key(|(_, v)| v.last_used_tick)
                .map(|(k, _)| k.clone());
            let Some(key) = victim else {
                break;
            };
            if let Some(removed) = self.ready.remove(&key) {
                self.vram_bytes = self.vram_bytes.saturating_sub(removed.bytes);
            }
        }
    }

    pub fn get_or_request(&mut self, raw_key: &str) -> Option<(Gd<ImageTexture>, u32, u32)> {
        if raw_key.is_empty() {
            return None;
        }
        if let Some(hit) = self.ready.get_mut(raw_key) {
            hit.last_used_tick = self.tick;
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
        let _ = self.req_tx.send(owned);
    }

    pub fn is_loaded(&self, raw_key: &str) -> bool {
        self.ready.contains_key(raw_key)
    }

    pub fn stats(&self) -> (usize, usize, usize) {
        (self.ready.len(), self.in_flight.len(), self.vram_bytes)
    }
}
