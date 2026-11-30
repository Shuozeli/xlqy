//! Directory shards of a packed (v2) origin and pack extraction.
//!
//! A shard (`index/<digest>.xwis`) lists every file of one directory:
//! its size, FNV-1a 64 checksum and placement — at its own URL ("single",
//! `assets/<dir>/<name>`) or at an offset inside one of the directory's
//! packs (`packs/<digest>.xpk`, the plain concatenation of its members in
//! name order). Format v1, little-endian:
//!
//! ```text
//! magic "XLQYWIS1" | version u32 = 1 | file_count u32 | pack_count u32
//! | directory digest [16] | body FNV-1a 64 u64
//! | packs: digest [16], bytes u32                       (pack_count times)
//! | files: name_len u16, name, size u32, fnv64 u64,
//!          pack u32 (0xFFFFFFFF = single), offset u32   (file_count times)
//! ```
//!
//! Decoding fails closed: the shard must be exactly the one the root index
//! names (length, directory digest, file count and bytes), names must be
//! strictly sorted plain file names, and every packed file must lie inside
//! its pack, whose members add up to its length. Extracted bytes are
//! checked against the per-file checksum.

use super::decode::{Cursor, IndexError};
use super::{fnv1a64, hex, DirectoryEntry};

pub const SHARD_MAGIC: &[u8; 8] = b"XLQYWIS1";
pub const SHARD_VERSION: u32 = 1;
pub const SHARD_HEADER_BYTES: usize = 44;
pub const SINGLE: u32 = u32::MAX;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PackRef {
    pub digest: [u8; 16],
    pub bytes: u32,
}

impl PackRef {
    /// `assets/`-relative path of the pack.
    pub fn path(&self) -> String {
        format!("packs/{}.xpk", hex(&self.digest))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Placement {
    Single,
    Packed { pack: usize, offset: u32 },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShardFile {
    pub name: String,
    pub size: u32,
    pub checksum: u64,
    pub placement: Placement,
}

impl ShardFile {
    /// Whether `bytes` are this file's content.
    pub fn matches(&self, bytes: &[u8]) -> bool {
        bytes.len() == self.size as usize && fnv1a64(bytes) == self.checksum
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Shard {
    pub directory: String,
    pub packs: Vec<PackRef>,
    pub files: Vec<ShardFile>,
}

/// One verified member slice inside a downloaded `.xpk` pack, allowing the
/// browser to extract and checksum members incrementally across frame budgets.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PackMemberMeta {
    pub relative: String,
    pub offset: usize,
    pub size: usize,
    pub checksum: u64,
}

impl PackMemberMeta {
    /// Extract and checksum this member from the verified pack buffer.
    pub fn extract(&self, bytes: &[u8]) -> Result<Vec<u8>, IndexError> {
        let end = self
            .offset
            .checked_add(self.size)
            .filter(|end| *end <= bytes.len())
            .ok_or(IndexError::PackLength)?;
        let slice = &bytes[self.offset..end];
        if fnv1a64(slice) != self.checksum {
            return Err(IndexError::FileChecksum(self.relative.clone()));
        }
        Ok(slice.to_vec())
    }
}

impl Shard {
    /// The shard entry of a plain file name of this directory.
    pub fn file(&self, name: &str) -> Option<&ShardFile> {
        self.files
            .binary_search_by(|file| file.name.as_str().cmp(name))
            .ok()
            .map(|index| &self.files[index])
    }

    /// Every file stored in pack `pack`.
    pub fn members(&self, pack: usize) -> impl Iterator<Item = &ShardFile> {
        self.files.iter().filter(move |file| {
            matches!(file.placement, Placement::Packed { pack: owner, .. } if owner == pack)
        })
    }

    /// Validate the pack length and list member slice metadata without hashing
    /// or copying any file bytes yet.
    pub fn pack_members(
        &self,
        pack: usize,
        bytes: &[u8],
    ) -> Result<Vec<PackMemberMeta>, IndexError> {
        let reference = self.packs.get(pack).ok_or(IndexError::PackLength)?;
        if bytes.len() != reference.bytes as usize {
            return Err(IndexError::PackLength);
        }
        Ok(self
            .members(pack)
            .map(|file| {
                let Placement::Packed { offset, .. } = file.placement else {
                    unreachable!("members are packed");
                };
                PackMemberMeta {
                    relative: format!("{}/{}", self.directory, file.name),
                    offset: offset as usize,
                    size: file.size as usize,
                    checksum: file.checksum,
                }
            })
            .collect())
    }

    /// Split fetched pack bytes into `(assets-relative path, bytes)` of each
    /// member, verifying the pack length and every member's checksum.
    pub fn unpack(&self, pack: usize, bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, IndexError> {
        self.pack_members(pack, bytes)?
            .into_iter()
            .map(|member| {
                let data = member.extract(bytes)?;
                Ok((member.relative, data))
            })
            .collect()
    }
}

fn safe_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains(':')
        && !name.chars().any(char::is_control)
}

/// Decode the shard of `entry` (a v2 root index entry).
pub fn decode_shard(bytes: &[u8], entry: &DirectoryEntry) -> Result<Shard, IndexError> {
    let mismatch = || IndexError::ShardMismatch(entry.path.clone());
    let reference = entry.shard.ok_or_else(mismatch)?;
    if bytes.len() != reference.bytes as usize {
        return Err(mismatch());
    }
    if bytes.len() < SHARD_HEADER_BYTES {
        return Err(IndexError::Truncated);
    }
    let mut cursor = Cursor { bytes, at: 0 };
    if cursor.take(8)? != SHARD_MAGIC {
        return Err(IndexError::BadMagic);
    }
    let version = cursor.u32()?;
    if version != SHARD_VERSION {
        return Err(IndexError::UnsupportedVersion(version));
    }
    let file_count = cursor.u32()? as usize;
    let pack_count = cursor.u32()? as usize;
    if cursor.digest()? != entry.digest || file_count != entry.files as usize {
        return Err(mismatch());
    }
    let checksum = cursor.u64()?;
    if fnv1a64(&bytes[SHARD_HEADER_BYTES..]) != checksum {
        return Err(IndexError::Checksum);
    }
    let mut packs = Vec::with_capacity(pack_count.min(4096));
    for _ in 0..pack_count {
        let digest = cursor.digest()?;
        let bytes = cursor.u32()?;
        packs.push(PackRef { digest, bytes });
    }
    let mut packed_bytes = vec![0u64; pack_count];
    let mut files: Vec<ShardFile> = Vec::with_capacity(file_count.min(65_536));
    for _ in 0..file_count {
        let length = usize::from(cursor.u16()?);
        let raw = cursor.take(length)?;
        let name = std::str::from_utf8(raw)
            .map_err(|_| IndexError::UnsafePath(String::from_utf8_lossy(raw).into_owned()))?
            .to_owned();
        if !safe_name(&name) {
            return Err(IndexError::UnsafePath(name));
        }
        if files.last().is_some_and(|last| last.name >= name) {
            return Err(IndexError::Unsorted(name));
        }
        let size = cursor.u32()?;
        let checksum = cursor.u64()?;
        let pack = cursor.u32()?;
        let offset = cursor.u32()?;
        let placement = if pack == SINGLE {
            if offset != 0 {
                return Err(IndexError::BadPlacement(name));
            }
            Placement::Single
        } else {
            let index = pack as usize;
            let end = u64::from(offset) + u64::from(size);
            match packs.get(index) {
                Some(reference) if end <= u64::from(reference.bytes) => {}
                _ => return Err(IndexError::BadPlacement(name)),
            }
            packed_bytes[index] += u64::from(size);
            Placement::Packed { pack: index, offset }
        };
        files.push(ShardFile {
            name,
            size,
            checksum,
            placement,
        });
    }
    if cursor.at != bytes.len() {
        return Err(IndexError::TrailingBytes);
    }
    let total: u64 = files.iter().map(|file| u64::from(file.size)).sum();
    if total != entry.bytes {
        return Err(mismatch());
    }
    if let Some(index) = (0..pack_count).find(|&i| packed_bytes[i] != u64::from(packs[i].bytes)) {
        return Err(IndexError::BadPlacement(packs[index].path()));
    }
    Ok(Shard {
        directory: entry.path.clone(),
        packs,
        files,
    })
}
