//! The typed content index of a web asset origin (`assets/content-index.bin`).
//!
//! A small binary table (not JSON), written by
//! `tools/web_assets/export_web_assets.py`: one entry per asset directory
//! with its file count, byte total and a content digest of every file in it.
//! The streaming client uses it to version persistent cache keys (a changed
//! file invalidates only its directory), to account bytes before fetching
//! and to bound prefetches. Format v1, little-endian:
//!
//! ```text
//! magic "XLQYWIX1" | version u32 = 1 | dir_count u32 | total_files u32
//! | total_bytes u64 | release digest [16] | entries FNV-1a 64 u64
//! | entries: path_len u16, path (UTF-8), files u32, bytes u64, digest [16]
//! ```
//!
//! Entries are strictly sorted by path bytes. Any violation fails the whole
//! index; a client without a valid index simply does not persist assets.
//!
//! Version 2 (a *packed* origin, `export_web_assets.py --pack`, used for
//! Cloudflare Pages Free) appends to every entry the BLAKE2b-128 digest and
//! byte length of the directory's shard (`index/<digest hex>.xwis`, see
//! [`shard`]), which places each file either at its own URL or inside a
//! content-addressed pack (`packs/<digest hex>.xpk`).

mod decode;
pub mod file_name;
pub mod shard;

pub use decode::decode;
#[cfg(test)]
pub use decode::IndexError;

pub const MAGIC: &[u8; 8] = b"XLQYWIX1";
pub const VERSION: u32 = 1;
pub const PACKED_VERSION: u32 = 2;
pub const HEADER_BYTES: usize = 52;
/// Bound on directories; today's package has a few hundred.
pub const MAX_DIRECTORIES: usize = 65_536;
/// Persistent-store key prefix of directory shards (`index/<digest hex>`).
pub const SHARD_KEY_PREFIX: &str = "index/";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DirectoryEntry {
    pub path: String,
    pub files: u32,
    pub bytes: u64,
    pub digest: [u8; 16],
    /// v2: the directory's shard; `None` in a v1 (one URL per file) index.
    pub shard: Option<ShardRef>,
}

/// A directory shard, named by its content digest.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ShardRef {
    pub digest: [u8; 16],
    pub bytes: u32,
}

impl ShardRef {
    /// `assets/`-relative path of the shard.
    pub fn path(&self) -> String {
        format!("index/{}.xwis", hex(&self.digest))
    }

    /// Persistent-store key of the shard: content-addressed, so it stays
    /// current exactly while the root index lists it.
    pub fn cache_key(&self) -> String {
        format!("{SHARD_KEY_PREFIX}{}", hex(&self.digest))
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ContentIndex {
    pub total_files: u32,
    pub total_bytes: u64,
    pub release: [u8; 16],
    pub directories: Vec<DirectoryEntry>,
}

impl ContentIndex {
    /// The directory entry that owns `relative` (`tiles/杭州城/0001_f000.png`
    /// -> `tiles/杭州城`). Files at the package root have none.
    pub fn directory_of(&self, relative: &str) -> Option<&DirectoryEntry> {
        let (directory, _) = relative.rsplit_once('/')?;
        self.directories
            .binary_search_by(|entry| entry.path.as_str().cmp(directory))
            .ok()
            .map(|index| &self.directories[index])
    }

    /// A persistent-cache key that changes whenever any file of the owning
    /// directory changes. `None` means the file must not be persisted.
    pub fn cache_key(&self, relative: &str) -> Option<String> {
        let entry = self.directory_of(relative)?;
        Some(format!("{}/{relative}", hex(&entry.digest[..8])))
    }

    /// Whether a persisted key still names current content.
    pub fn is_current(&self, key: &str) -> bool {
        if let Some(digest) = key.strip_prefix(SHARD_KEY_PREFIX) {
            return self.directories.iter().any(|entry| {
                entry
                    .shard
                    .is_some_and(|shard| hex(&shard.digest) == digest)
            });
        }
        key.split_once('/')
            .is_some_and(|(_, relative)| self.cache_key(relative).as_deref() == Some(key))
    }

    /// Whether files are placed by shards (v2) instead of one URL each.
    pub fn is_packed(&self) -> bool {
        self.directories
            .first()
            .is_some_and(|entry| entry.shard.is_some())
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// FNV-1a 64, the integrity checksum over the entry section (and, in v2,
/// over every file's bytes).
pub fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod v2_tests;
