//! Zero-copy Android APK `pread` + XLPK v1 shard + local directory asset
//! reader implementing [`PackageRead`]. Every asset comes from the APK (or,
//! in desktop development, a local `assets/` directory); nothing is
//! downloaded (docs/mobile-redesign.md §0).
//!
//! On Android (`--apk-path=/data/app/.../base.apk`), uncompressed `XLPK` v1
//! shards (`assets/xlqy-assets-*.pack` + `assets/xlqy-assets.idx`) are located
//! once via the APK's ZIP / ZIP64 Central Directory and read on demand via
//! positional `read_at` (`pread64`), requiring 0 MB of whole-archive memory
//! buffers and 0 JNI calls per asset.

mod index;
mod shards;

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use shards::ApkShards;

use crate::package_assets::{
    content_index::ContentIndex,
    frames::DecodedSheet,
    relative_path,
    sheet_cache::SheetCache,
    stream::{
        lru::ByteLru,
        packed::{Locate, Locator},
    },
    AssetError, AssetReference, PackageRead, MAX_ASSET_BYTES,
};

/// Tight mobile decoded-sheet cache (24 MiB vs 96 MiB on desktop) so WASM/native
/// heap stays compact on mobile devices.
const MOBILE_SHEET_CACHE_BYTES: usize = 24 * 1024 * 1024;

/// Bounded unpacked member cache (12 MiB) for sibling frames within a `.pack`.
const UNPACKED_MEMBER_LRU_BYTES: usize = 12 * 1024 * 1024;

struct PackedState {
    locator: Locator,
    unpacked: ByteLru,
}

pub struct NativeAssetStore {
    apk: Option<ApkShards>,
    packed: Mutex<Option<PackedState>>,
    local_assets_dir: Option<PathBuf>,
    sheets: Mutex<SheetCache>,
}

impl std::fmt::Debug for NativeAssetStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NativeAssetStore")
            .field("has_apk", &self.apk.is_some())
            .field("local_assets_dir", &self.local_assets_dir)
            .finish()
    }
}

fn safe_join(root: &Path, rel: &str) -> Option<PathBuf> {
    let trimmed = rel.trim_start_matches('/');
    if trimmed.is_empty()
        || trimmed
            .split('/')
            .any(|seg| seg.is_empty() || seg == "." || seg == "..")
    {
        return None;
    }
    Some(root.join(trimmed))
}

impl NativeAssetStore {
    pub fn new(apk_path: Option<&Path>, local_assets_dir: Option<&Path>) -> Self {
        let apk = apk_path.and_then(ApkShards::open);
        let content_idx = Self::load_content_index(apk.as_ref());
        let packed = content_idx.map(|idx| PackedState {
            locator: Locator::new(Some(Arc::new(idx))),
            unpacked: ByteLru::new(UNPACKED_MEMBER_LRU_BYTES),
        });
        Self {
            apk,
            packed: Mutex::new(packed),
            local_assets_dir: local_assets_dir
                .filter(|p| p.is_dir())
                .map(Path::to_path_buf),
            sheets: Mutex::new(SheetCache::new(MOBILE_SHEET_CACHE_BYTES)),
        }
    }

    pub fn set_local_assets_dir(&mut self, dir: PathBuf) {
        if dir.is_dir() {
            self.local_assets_dir = Some(dir);
        }
    }

    fn load_content_index(apk: Option<&ApkShards>) -> Option<ContentIndex> {
        let raw = apk?.read_xlpk_key("assets/content-index.bin")?;
        crate::package_assets::content_index::decode(&raw).ok()
    }

    /// Read a raw `assets/...` key (used by `Locator` for `index/*.shard`, `packs/*.pack`, and singles).
    pub fn read_raw_origin_entry(&self, relative_inside_assets: &str) -> Option<Vec<u8>> {
        let xlpk_key = format!("assets/{}", relative_inside_assets.trim_start_matches('/'));
        if let Some(apk) = &self.apk {
            if let Some(bytes) = apk.read_xlpk_key(&xlpk_key) {
                return Some(bytes);
            }
        }
        if let Some(dir) = &self.local_assets_dir {
            if let Some(p) = safe_join(dir, relative_inside_assets) {
                if let Ok(bytes) = std::fs::read(p) {
                    return Some(bytes);
                }
            }
        }
        None
    }

    /// Read any relative path under `assets/` (e.g. `"fonts/cjk.ttf"`, `"maps/..."`, `"player/..."`).
    pub fn read_relative(&self, relative: &str) -> Result<Vec<u8>, AssetError> {
        let rel = relative
            .trim_start_matches('/')
            .strip_prefix("assets/")
            .unwrap_or_else(|| relative.trim_start_matches('/'));
        if rel.is_empty() {
            return Err(AssetError::InvalidReference);
        }

        // 1. Local unpacked `assets/` directory (desktop / headless development)
        if let Some(dir) = &self.local_assets_dir {
            if let Some(p) = safe_join(dir, rel) {
                if let Ok(bytes) = std::fs::read(p) {
                    if bytes.len() > MAX_ASSET_BYTES {
                        return Err(AssetError::TooLarge);
                    }
                    return Ok(bytes);
                }
            }
        }

        // 2. Content-indexed APK XLPK v1 shards (`Locator` -> `Single` or `Pack`)
        let mut packed_guard = self.packed.lock().unwrap();
        if let Some(state) = packed_guard.as_mut() {
            if let Some(hit) = state.unpacked.get(rel) {
                return Ok(hit.as_ref().clone());
            }
            for _ in 0..4 {
                match state.locator.locate(rel) {
                    Locate::Url => {
                        return self
                            .read_raw_origin_entry(rel)
                            .ok_or(AssetError::MissingFile);
                    }
                    Locate::Missing => break,
                    Locate::NeedShard { directory, shard } => {
                        let shard_bytes = self
                            .read_raw_origin_entry(&shard.path())
                            .ok_or(AssetError::MissingFile)?;
                        if !state.locator.insert_shard(&directory, &shard_bytes) {
                            return Err(AssetError::ReadFailed);
                        }
                    }
                    Locate::Single { file } => {
                        let bytes = self
                            .read_raw_origin_entry(rel)
                            .ok_or(AssetError::MissingFile)?;
                        if !file.matches(&bytes) {
                            return Err(AssetError::ReadFailed);
                        }
                        return Ok(bytes);
                    }
                    Locate::Pack {
                        directory,
                        pack,
                        path,
                    } => {
                        let pack_bytes = self
                            .read_raw_origin_entry(&path)
                            .ok_or(AssetError::MissingFile)?;
                        let members = state
                            .locator
                            .unpack(&directory, pack, &pack_bytes)
                            .ok_or(AssetError::ReadFailed)?;
                        let mut target_out = None;
                        for (member_rel, data) in members {
                            if member_rel == rel {
                                target_out = Some(data.clone());
                            }
                            state.unpacked.insert(member_rel, Arc::new(data));
                        }
                        if let Some(found) = target_out {
                            return Ok(found);
                        }
                        return Err(AssetError::MissingFile);
                    }
                }
            }
        }
        drop(packed_guard);

        // 3. Direct XLPK entry fallback (e.g. `assets/catalogue/zh-cn.fbs`)
        self.read_raw_origin_entry(rel)
            .ok_or(AssetError::MissingFile)
    }

    /// A streaming reader over one stored (uncompressed) APK asset, and its
    /// size: for large files that should not be read into memory at once.
    pub fn apk_asset_reader(&self, name_under_assets: &str) -> Option<(impl std::io::Read, u64)> {
        use std::io::{Read, Seek, SeekFrom};
        let apk = self.apk.as_ref()?;
        let full = if name_under_assets.starts_with("assets/") {
            name_under_assets.to_owned()
        } else {
            format!("assets/{name_under_assets}")
        };
        let slice = *apk.apk_entries.get(&full)?;
        let mut file = apk.apk_file.try_clone().ok()?;
        file.seek(SeekFrom::Start(slice.data_offset)).ok()?;
        Some((file.take(slice.size), slice.size))
    }

    pub fn read_apk_meta_file(&self, name_under_assets: &str) -> Option<String> {
        let bytes = self.apk.as_ref()?.read_apk_asset(name_under_assets)?;
        String::from_utf8(bytes).ok()
    }

    /// Forget decoded sheets and unpacked files; they are read again on use.
    pub fn drop_decoded(&self) {
        if let Ok(mut sheets) = self.sheets.lock() {
            *sheets = SheetCache::new(MOBILE_SHEET_CACHE_BYTES);
        }
        if let Ok(mut packed) = self.packed.lock() {
            if let Some(state) = packed.as_mut() {
                state.unpacked = ByteLru::new(UNPACKED_MEMBER_LRU_BYTES);
            }
        }
    }

    pub fn read_catalogue_bytes(&self, locale_file: &str) -> Option<Vec<u8>> {
        let rel = format!("catalogue/{locale_file}");
        self.read_relative(&rel).ok()
    }

    pub fn read_map_resource(&self, map_name: &str) -> Option<xlqy_core::MapResource> {
        let rel = crate::package_assets::map_file(map_name)?;
        let frame = self.read_relative(rel).ok()?;
        match xlqy_wire::decode_s2c(&frame) {
            xlqy_wire::S2cKind::MapResource(res) if res.map == map_name => Some(*res),
            _ => None,
        }
    }

    pub fn cache_decoded_sheet(&self, relative: &str, bytes: &[u8]) -> Option<Arc<DecodedSheet>> {
        if let Some(hit) = self.sheets.lock().unwrap().get(relative) {
            return Some(hit);
        }
        let decoded = Arc::new(DecodedSheet::decode(bytes).ok()?);
        self.sheets
            .lock()
            .unwrap()
            .insert(relative.to_owned(), Arc::clone(&decoded));
        Some(decoded)
    }
}

impl PackageRead for NativeAssetStore {
    fn read(&self, reference: AssetReference<'_>) -> Result<Vec<u8>, AssetError> {
        let rel = relative_path(reference)?;
        self.read_relative(&rel)
    }

    fn decoded_sheet(&self, reference: AssetReference<'_>) -> Option<Arc<DecodedSheet>> {
        let rel = relative_path(reference).ok()?;
        if let Some(hit) = self.sheets.lock().unwrap().get(&rel) {
            return Some(hit);
        }
        let bytes = self.read_relative(&rel).ok()?;
        self.cache_decoded_sheet(&rel, &bytes)
    }
}
