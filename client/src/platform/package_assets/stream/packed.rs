//! Where a file's bytes come from on a packed (content index v2) origin.
//!
//! The browser stream asks [`Locator::locate`] for every file it must fetch
//! from the network. On a v1 origin (or without an index) the answer is the
//! file's own URL. On a v2 origin the directory's shard must be known first
//! (fetched once, coalesced, persisted under its content key); it then says
//! whether the file is single (its own URL, checked against the shard) or
//! lives in a pack, which is fetched whole and split into every member so
//! later requests for its siblings never touch the network. Files a packed
//! index does not list fail closed (`Missing`) instead of falling back to a
//! per-file URL.

use std::collections::HashMap;
use std::sync::Arc;

use crate::package_assets::content_index::shard::{
    decode_shard, PackMemberMeta, Placement, Shard, ShardFile,
};
use crate::package_assets::content_index::{ContentIndex, ShardRef};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Locate {
    /// v1 origin or no index: fetch `assets/<relative>` as is.
    Url,
    /// Fetch and [`Locator::insert_shard`] this directory's shard first.
    NeedShard { directory: String, shard: ShardRef },
    /// Fetch `assets/<relative>` and check it against `file`.
    Single { file: ShardFile },
    /// Fetch the pack at `path` and [`Locator::unpack`] it.
    Pack {
        directory: String,
        pack: usize,
        path: String,
    },
    /// Not part of the packed origin: fails closed.
    Missing,
}

#[derive(Default)]
pub struct Locator {
    index: Option<Arc<ContentIndex>>,
    shards: HashMap<String, Arc<Shard>>,
}

impl Locator {
    pub fn new(index: Option<Arc<ContentIndex>>) -> Self {
        Self {
            index,
            shards: HashMap::new(),
        }
    }

    pub fn is_packed(&self) -> bool {
        self.index.as_ref().is_some_and(|index| index.is_packed())
    }

    pub fn locate(&self, relative: &str) -> Locate {
        let Some(index) = self.index.as_ref().filter(|index| index.is_packed()) else {
            return Locate::Url;
        };
        let (Some(entry), Some((_, name))) = (index.directory_of(relative), relative.rsplit_once('/'))
        else {
            return Locate::Missing;
        };
        let Some(shard) = self.shards.get(&entry.path) else {
            return match entry.shard {
                Some(shard) => Locate::NeedShard {
                    directory: entry.path.clone(),
                    shard,
                },
                None => Locate::Missing,
            };
        };
        match shard.file(name) {
            None => Locate::Missing,
            Some(file) => match file.placement {
                Placement::Single => Locate::Single { file: file.clone() },
                Placement::Packed { pack, .. } => Locate::Pack {
                    directory: entry.path.clone(),
                    pack,
                    path: shard.packs[pack].path(),
                },
            },
        }
    }

    /// Decode and keep a fetched (or persisted) shard; `false` when it is
    /// not the shard the index names.
    pub fn insert_shard(&mut self, directory: &str, bytes: &[u8]) -> bool {
        let Some(entry) = self
            .index
            .as_ref()
            .and_then(|index| index.directories.iter().find(|entry| entry.path == directory))
        else {
            return false;
        };
        match decode_shard(bytes, entry) {
            Ok(shard) => {
                self.shards.insert(directory.to_owned(), Arc::new(shard));
                true
            }
            Err(_) => false,
        }
    }

    /// The size of one pack of a known shard (the loading bar's total).
    pub fn pack_bytes(&self, directory: &str, pack: usize) -> Option<u64> {
        let pack = self.shards.get(directory)?.packs.get(pack)?;
        Some(u64::from(pack.bytes))
    }

    pub fn has_shard(&self, directory: &str) -> bool {
        self.shards.contains_key(directory)
    }

    /// Incremental frame-budgeted unpacker for a fetched pack (length-checked,
    /// zero-copy up front). Each `step` extracts at most `max_files` / `max_bytes`
    /// (always advancing at least one file so oversized entries make progress).
    pub fn unpacker(&self, directory: &str, pack: usize, bytes: &[u8]) -> Option<PackUnpacker> {
        let members = self.shards.get(directory)?.pack_members(pack, bytes).ok()?;
        Some(PackUnpacker { members, cursor: 0 })
    }

    /// Every member of a fetched pack as `(relative path, bytes)`; `None`
    /// when the pack is not the one the shard names (length or checksum).
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub fn unpack(&self, directory: &str, pack: usize, bytes: &[u8]) -> Option<Vec<(String, Vec<u8>)>> {
        self.shards.get(directory)?.unpack(pack, bytes).ok()
    }
}

/// Chunked `.xpk` pack unpacker shared between the browser's `budget::run`
/// loop and native unit tests.
pub struct PackUnpacker {
    members: Vec<PackMemberMeta>,
    cursor: usize,
}

impl PackUnpacker {
    pub fn is_done(&self) -> bool {
        self.cursor >= self.members.len()
    }

    /// Extract and checksum the next bounded slice of pack members.
    /// Always processes at least one member per call so files larger than
    /// `max_bytes` still make progress.
    pub fn step(
        &mut self,
        pack_bytes: &[u8],
        max_files: usize,
        max_bytes: usize,
    ) -> Option<Vec<(String, Vec<u8>)>> {
        let mut files_done = 0;
        let mut bytes_done = 0;
        let mut extracted = Vec::new();
        while self.cursor < self.members.len()
            && (files_done == 0 || (files_done < max_files && bytes_done < max_bytes))
        {
            let meta = &self.members[self.cursor];
            let data = meta.extract(pack_bytes).ok()?;
            bytes_done += data.len();
            files_done += 1;
            extracted.push((meta.relative.clone(), data));
            self.cursor += 1;
        }
        Some(extracted)
    }
}
