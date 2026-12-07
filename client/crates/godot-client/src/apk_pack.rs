//! Zero-copy Android APK `pread` + XLPK v1 shard + differential hot-update +
//! local directory asset reader implementing [`PackageRead`].
//!
//! On Android (`--apk-path=/data/app/.../base.apk`), uncompressed `XLPK` v1
//! shards (`assets/xlqy-assets-*.pack` + `assets/xlqy-assets.idx`) are located
//! once via the APK's ZIP / ZIP64 Central Directory and read on demand via
//! positional `read_at` (`pread64`), requiring 0 MB of whole-archive memory
//! buffers and 0 JNI calls per asset.

use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::package_assets::content_index::ContentIndex;
use crate::package_assets::frames::DecodedSheet;
use crate::package_assets::sheet_cache::SheetCache;
use crate::package_assets::stream::lru::ByteLru;
use crate::package_assets::stream::packed::{Locate, Locator};
use crate::package_assets::{relative_path, AssetError, AssetReference, PackageRead, MAX_ASSET_BYTES};

/// Tight mobile decoded-sheet cache (24 MiB vs 96 MiB on desktop) so WASM/native
/// heap stays compact on mobile devices.
const MOBILE_SHEET_CACHE_BYTES: usize = 24 * 1024 * 1024;
/// Bounded unpacked member cache (12 MiB) for sibling frames within a `.pack`.
const UNPACKED_MEMBER_LRU_BYTES: usize = 12 * 1024 * 1024;

#[derive(Clone, Copy, Debug)]
struct ZipSlice {
    data_offset: u64,
    size: u64,
}

#[derive(Clone, Copy, Debug)]
struct XlpkEntry {
    shard_id: u16,
    offset: u64,
    length: u32,
    mime_code: u8,
}

struct ApkShards {
    apk_file: File,
    apk_entries: HashMap<String, ZipSlice>,
    shard_slices: Vec<ZipSlice>,
    xlpk_index: HashMap<String, XlpkEntry>,
}

struct PackedState {
    locator: Locator,
    unpacked: ByteLru,
}

pub struct NativeAssetStore {
    apk: Option<ApkShards>,
    packed: Mutex<Option<PackedState>>,
    local_assets_dir: Option<PathBuf>,
    hot_update_root: Option<PathBuf>,
    sheets: Mutex<SheetCache>,
}

impl std::fmt::Debug for NativeAssetStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NativeAssetStore")
            .field("has_apk", &self.apk.is_some())
            .field("local_assets_dir", &self.local_assets_dir)
            .field("hot_update_root", &self.hot_update_root)
            .finish()
    }
}

#[cfg(unix)]
fn read_exact_at(file: &File, mut buf: &mut [u8], mut offset: u64) -> std::io::Result<()> {
    use std::os::unix::fs::FileExt;
    while !buf.is_empty() {
        let n = file.read_at(buf, offset)?;
        if n == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "short pread",
            ));
        }
        buf = &mut buf[n..];
        offset += n as u64;
    }
    Ok(())
}

#[cfg(not(unix))]
fn read_exact_at(file: &File, buf: &mut [u8], offset: u64) -> std::io::Result<()> {
    use std::io::{Read, Seek, SeekFrom};
    let mut clone = file.try_clone()?;
    clone.seek(SeekFrom::Start(offset))?;
    clone.read_exact(buf)
}

fn u16_le(b: &[u8], at: usize) -> Option<u16> {
    let s = b.get(at..at + 2)?;
    Some(u16::from_le_bytes([s[0], s[1]]))
}

fn u32_le(b: &[u8], at: usize) -> Option<u32> {
    let s = b.get(at..at + 4)?;
    Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn u64_le(b: &[u8], at: usize) -> Option<u64> {
    let s = b.get(at..at + 8)?;
    Some(u64::from_le_bytes([
        s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7],
    ]))
}

/// Parse uncompressed (`STORE`, method 0) `assets/...` entries from an APK
/// (supporting both standard ZIP and ZIP64 for >4 GiB / >65535-entry APKs).
fn index_apk_stored_assets(apk_file: &File) -> Option<HashMap<String, ZipSlice>> {
    let file_len = apk_file.metadata().ok()?.len();
    let tail_len = file_len.min(65_557) as usize;
    let tail_start = file_len - tail_len as u64;
    let mut tail = vec![0u8; tail_len];
    read_exact_at(apk_file, &mut tail, tail_start).ok()?;

    // Scan backwards for End of Central Directory signature 0x06054b50.
    let mut eocd_pos = None;
    for i in (0..=tail.len().saturating_sub(22)).rev() {
        if u32_le(&tail, i) == Some(0x0605_4b50) {
            eocd_pos = Some(i);
            break;
        }
    }
    let eocd = eocd_pos?;
    let mut cd_size = u32_le(&tail, eocd + 12)? as u64;
    let mut cd_offset = u32_le(&tail, eocd + 16)? as u64;

    // Check ZIP64 EOCD Locator (20 bytes immediately preceding EOCD: 0x07064b50).
    if eocd >= 20 && u32_le(&tail, eocd - 20) == Some(0x0706_4b50) {
        if let Some(z64_eocd_offset) = u64_le(&tail, eocd - 12) {
            let mut z64 = [0u8; 56];
            if read_exact_at(apk_file, &mut z64, z64_eocd_offset).is_ok()
                && u32_le(&z64, 0) == Some(0x0606_4b50)
            {
                if let (Some(sz), Some(off)) = (u64_le(&z64, 40), u64_le(&z64, 48)) {
                    cd_size = sz;
                    cd_offset = off;
                }
            }
        }
    }

    if cd_size > 64 * 1024 * 1024 || cd_offset + cd_size > file_len {
        return None;
    }
    let mut cd = vec![0u8; cd_size as usize];
    read_exact_at(apk_file, &mut cd, cd_offset).ok()?;

    let mut out = HashMap::new();
    let mut cur = 0usize;
    while cur + 46 <= cd.len() {
        if u32_le(&cd, cur) != Some(0x0201_4b50) {
            break;
        }
        let method = u16_le(&cd, cur + 10)?;
        let mut comp_size = u32_le(&cd, cur + 20)? as u64;
        let mut uncomp_size = u32_le(&cd, cur + 24)? as u64;
        let name_len = u16_le(&cd, cur + 28)? as usize;
        let extra_len = u16_le(&cd, cur + 30)? as usize;
        let comment_len = u16_le(&cd, cur + 32)? as usize;
        let mut lfh_offset = u32_le(&cd, cur + 42)? as u64;

        let name_end = cur + 46 + name_len;
        let extra_end = name_end + extra_len;
        let next = extra_end + comment_len;
        if next > cd.len() {
            break;
        }

        if let Ok(name) = std::str::from_utf8(&cd[cur + 46..name_end]) {
            if method == 0 && name.starts_with("assets/") {
                // Parse ZIP64 extra field (header ID 0x0001) if any 32-bit field overflowed.
                if uncomp_size == 0xFFFF_FFFF
                    || comp_size == 0xFFFF_FFFF
                    || lfh_offset == 0xFFFF_FFFF
                {
                    let extra = &cd[name_end..extra_end];
                    let mut ep = 0usize;
                    while ep + 4 <= extra.len() {
                        let id = u16_le(extra, ep).unwrap_or(0);
                        let sz = u16_le(extra, ep + 2).unwrap_or(0) as usize;
                        if ep + 4 + sz > extra.len() {
                            break;
                        }
                        if id == 0x0001 {
                            let mut zp = ep + 4;
                            if uncomp_size == 0xFFFF_FFFF && zp + 8 <= ep + 4 + sz {
                                uncomp_size = u64_le(extra, zp).unwrap_or(uncomp_size);
                                zp += 8;
                            }
                            if comp_size == 0xFFFF_FFFF && zp + 8 <= ep + 4 + sz {
                                zp += 8;
                            }
                            if lfh_offset == 0xFFFF_FFFF && zp + 8 <= ep + 4 + sz {
                                lfh_offset = u64_le(extra, zp).unwrap_or(lfh_offset);
                            }
                            break;
                        }
                        ep += 4 + sz;
                    }
                }

                // Read 30-byte Local File Header to get exact variable extra length.
                let mut lfh = [0u8; 30];
                if read_exact_at(apk_file, &mut lfh, lfh_offset).is_ok()
                    && u32_le(&lfh, 0) == Some(0x0403_4b50)
                {
                    let lfh_name = u16_le(&lfh, 26).unwrap_or(0) as u64;
                    let lfh_extra = u16_le(&lfh, 28).unwrap_or(0) as u64;
                    let data_offset = lfh_offset + 30 + lfh_name + lfh_extra;
                    out.insert(
                        name.to_owned(),
                        ZipSlice {
                            data_offset,
                            size: uncomp_size,
                        },
                    );
                }
            }
        }
        cur = next;
    }
    Some(out)
}

fn parse_xlpk_index(raw: &[u8]) -> Option<(usize, HashMap<String, XlpkEntry>)> {
    if raw.len() < 16 || &raw[0..4] != b"XLPK" {
        return None;
    }
    let version = u32_le(raw, 4)?;
    if version != 1 {
        return None;
    }
    let shard_count = u32_le(raw, 8)? as usize;
    let count = u32_le(raw, 12)? as usize;
    let mut map = HashMap::with_capacity(count);
    let mut pos = 16usize;
    for _ in 0..count {
        let path_len = u16_le(raw, pos)? as usize;
        pos += 2;
        let path_bytes = raw.get(pos..pos + path_len)?;
        let path = std::str::from_utf8(path_bytes).ok()?.to_owned();
        pos += path_len;
        let shard_id = u16_le(raw, pos)?;
        pos += 2;
        let offset = u64_le(raw, pos)?;
        pos += 8;
        let length = u32_le(raw, pos)?;
        pos += 4;
        let mime_code = *raw.get(pos)?;
        pos += 1;
        map.insert(
            path,
            XlpkEntry {
                shard_id,
                offset,
                length,
                mime_code,
            },
        );
    }
    Some((shard_count, map))
}

impl ApkShards {
    fn open(apk_path: &Path) -> Option<Self> {
        let apk_file = File::open(apk_path).ok()?;
        let apk_entries = index_apk_stored_assets(&apk_file)?;
        let idx_slice = apk_entries.get("assets/xlqy-assets.idx").copied()?;
        let mut idx_bytes = vec![0u8; idx_slice.size as usize];
        read_exact_at(&apk_file, &mut idx_bytes, idx_slice.data_offset).ok()?;
        let (shard_count, xlpk_index) = parse_xlpk_index(&idx_bytes)?;
        let mut shard_slices = Vec::with_capacity(shard_count);
        for sid in 0..shard_count {
            let key = format!("assets/xlqy-assets-{sid}.pack");
            shard_slices.push(*apk_entries.get(&key)?);
        }
        Some(Self {
            apk_file,
            apk_entries,
            shard_slices,
            xlpk_index,
        })
    }

    fn read_apk_asset(&self, asset_path: &str) -> Option<Vec<u8>> {
        let full = if asset_path.starts_with("assets/") {
            asset_path.to_owned()
        } else {
            format!("assets/{asset_path}")
        };
        let slice = self.apk_entries.get(&full)?;
        if slice.size > MAX_ASSET_BYTES as u64 {
            return None;
        }
        let mut buf = vec![0u8; slice.size as usize];
        read_exact_at(&self.apk_file, &mut buf, slice.data_offset).ok()?;
        Some(buf)
    }

    fn read_xlpk_key(&self, key: &str) -> Option<Vec<u8>> {
        let entry = self.xlpk_index.get(key)?;
        // MIME_JSON_RETIRED == 255
        if entry.mime_code == 255 || (entry.length as usize) > MAX_ASSET_BYTES {
            return None;
        }
        let shard = self.shard_slices.get(entry.shard_id as usize)?;
        if entry.offset + u64::from(entry.length) > shard.size {
            return None;
        }
        let mut buf = vec![0u8; entry.length as usize];
        read_exact_at(&self.apk_file, &mut buf, shard.data_offset + entry.offset).ok()?;
        Some(buf)
    }
}

fn safe_join(root: &Path, rel: &str) -> Option<PathBuf> {
    let trimmed = rel.trim_start_matches('/');
    if trimmed.is_empty() || trimmed.split('/').any(|seg| seg.is_empty() || seg == "." || seg == "..") {
        return None;
    }
    Some(root.join(trimmed))
}

impl NativeAssetStore {
    pub fn new(
        apk_path: Option<&Path>,
        local_assets_dir: Option<&Path>,
        hot_update_root: Option<&Path>,
    ) -> Self {
        let apk = apk_path.and_then(ApkShards::open);
        let content_idx = Self::load_initial_content_index(apk.as_ref(), hot_update_root);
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
            hot_update_root: hot_update_root.map(Path::to_path_buf),
            sheets: Mutex::new(SheetCache::new(MOBILE_SHEET_CACHE_BYTES)),
        }
    }

    fn load_initial_content_index(
        apk: Option<&ApkShards>,
        hot_update_root: Option<&Path>,
    ) -> Option<ContentIndex> {
        if let Some(root) = hot_update_root {
            if let Some(p) = safe_join(&root.join("current"), "assets/content-index.bin") {
                if let Ok(bytes) = std::fs::read(p) {
                    if let Ok(idx) = crate::package_assets::content_index::decode(&bytes) {
                        return Some(idx);
                    }
                }
            }
        }
        let raw = apk?.read_xlpk_key("assets/content-index.bin")?;
        crate::package_assets::content_index::decode(&raw).ok()
    }

    pub fn reload_hot_update_index(&self) {
        if let Some(idx) =
            Self::load_initial_content_index(self.apk.as_ref(), self.hot_update_root.as_deref())
        {
            *self.packed.lock().unwrap() = Some(PackedState {
                locator: Locator::new(Some(Arc::new(idx))),
                unpacked: ByteLru::new(UNPACKED_MEMBER_LRU_BYTES),
            });
        }
    }

    /// Read a raw `assets/...` key (used by `Locator` for `index/*.shard`, `packs/*.pack`, and singles).
    pub fn read_raw_origin_entry(&self, relative_inside_assets: &str) -> Option<Vec<u8>> {
        let xlpk_key = format!("assets/{}", relative_inside_assets.trim_start_matches('/'));
        if let Some(root) = &self.hot_update_root {
            if let Some(p) = safe_join(&root.join("current"), &xlpk_key) {
                if let Ok(bytes) = std::fs::read(p) {
                    return Some(bytes);
                }
            }
        }
        if let Some(apk) = &self.apk {
            if let Some(bytes) = apk.read_xlpk_key(&xlpk_key) {
                return Some(bytes);
            }
        }
        if let Some(root) = &self.hot_update_root {
            if let Some(p) = safe_join(&root.join("cache"), &xlpk_key) {
                if let Ok(bytes) = std::fs::read(p) {
                    return Some(bytes);
                }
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

        // 1. Hot-update direct file override (`current/assets/<rel>`)
        if let Some(root) = &self.hot_update_root {
            if let Some(p) = safe_join(&root.join("current/assets"), rel) {
                if let Ok(bytes) = std::fs::read(p) {
                    if bytes.len() <= MAX_ASSET_BYTES {
                        return Ok(bytes);
                    }
                }
            }
        }

        // 2. Local unpacked `assets/` directory (desktop / headless development)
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

        // 3. Content-indexed APK XLPK v1 shards (`Locator` -> `Single` or `Pack`)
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

        // 4. Direct XLPK entry fallback (e.g. `assets/catalogue/zh-cn.fbs`)
        self.read_raw_origin_entry(rel).ok_or(AssetError::MissingFile)
    }

    pub fn read_apk_meta_file(&self, name_under_assets: &str) -> Option<String> {
        if let Some(root) = &self.hot_update_root {
            if let Some(p) = safe_join(&root.join("current"), name_under_assets) {
                if let Ok(s) = std::fs::read_to_string(p) {
                    return Some(s);
                }
            }
        }
        let bytes = self.apk.as_ref()?.read_apk_asset(name_under_assets)?;
        String::from_utf8(bytes).ok()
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
