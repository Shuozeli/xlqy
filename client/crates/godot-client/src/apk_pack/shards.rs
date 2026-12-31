//! The packs of an APK that is split into parts.

use std::{collections::HashMap, fs::File, path::Path};

use super::index::{index_apk_stored_assets, parse_xlpk_index, read_exact_at, XlpkEntry, ZipSlice};
use crate::package_assets::MAX_ASSET_BYTES;

pub(super) struct ApkShards {
    pub(super) apk_file: File,
    pub(super) apk_entries: HashMap<String, ZipSlice>,
    pub(super) shard_slices: Vec<ZipSlice>,
    pub(super) xlpk_index: HashMap<String, XlpkEntry>,
}

impl ApkShards {
    pub(super) fn open(apk_path: &Path) -> Option<Self> {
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

    pub(super) fn read_apk_asset(&self, asset_path: &str) -> Option<Vec<u8>> {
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

    pub(super) fn read_xlpk_key(&self, key: &str) -> Option<Vec<u8>> {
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
