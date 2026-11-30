//! Strict decoder for content index v1/v2. Unknown versions, truncation,
//! unsorted or unsafe paths and checksum mismatches all fail closed.

use std::fmt;

use super::{
    fnv1a64, ContentIndex, DirectoryEntry, ShardRef, HEADER_BYTES, MAGIC, MAX_DIRECTORIES,
    PACKED_VERSION, VERSION,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum IndexError {
    BadMagic,
    UnsupportedVersion(u32),
    Truncated,
    TooManyDirectories,
    Checksum,
    UnsafePath(String),
    Unsorted(String),
    Totals,
    TrailingBytes,
    /// v2: a shard that is not the one the root index names (length,
    /// directory digest, file count or bytes differ), or a v1 directory.
    ShardMismatch(String),
    /// v2: a file placed outside its pack, or a pack whose members do not
    /// add up to its length.
    BadPlacement(String),
    /// v2: fetched pack bytes of the wrong length.
    PackLength,
    /// v2: a file's bytes do not match the shard's checksum.
    FileChecksum(String),
}

impl fmt::Display for IndexError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "content index: {self:?}")
    }
}

impl std::error::Error for IndexError {}

pub(super) struct Cursor<'a> {
    pub(super) bytes: &'a [u8],
    pub(super) at: usize,
}

impl<'a> Cursor<'a> {
    pub(super) fn take(&mut self, count: usize) -> Result<&'a [u8], IndexError> {
        let end = self.at.checked_add(count).ok_or(IndexError::Truncated)?;
        let slice = self.bytes.get(self.at..end).ok_or(IndexError::Truncated)?;
        self.at = end;
        Ok(slice)
    }

    pub(super) fn u16(&mut self) -> Result<u16, IndexError> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }

    pub(super) fn u32(&mut self) -> Result<u32, IndexError> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }

    pub(super) fn u64(&mut self) -> Result<u64, IndexError> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }

    pub(super) fn digest(&mut self) -> Result<[u8; 16], IndexError> {
        Ok(self.take(16)?.try_into().unwrap())
    }
}

pub(super) fn safe_directory(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.ends_with('/')
        && !path.contains('\\')
        && !path.contains(':')
        && !path.chars().any(char::is_control)
        && path
            .split('/')
            .all(|segment| !segment.is_empty() && segment != "." && segment != "..")
}

pub fn decode(bytes: &[u8]) -> Result<ContentIndex, IndexError> {
    if bytes.len() < HEADER_BYTES {
        return Err(IndexError::Truncated);
    }
    let mut cursor = Cursor { bytes, at: 0 };
    if cursor.take(8)? != MAGIC {
        return Err(IndexError::BadMagic);
    }
    let version = cursor.u32()?;
    if version != VERSION && version != PACKED_VERSION {
        return Err(IndexError::UnsupportedVersion(version));
    }
    let count = cursor.u32()? as usize;
    if count > MAX_DIRECTORIES {
        return Err(IndexError::TooManyDirectories);
    }
    let total_files = cursor.u32()?;
    let total_bytes = cursor.u64()?;
    let release = cursor.digest()?;
    let checksum = cursor.u64()?;
    if fnv1a64(&bytes[HEADER_BYTES..]) != checksum {
        return Err(IndexError::Checksum);
    }
    let mut directories: Vec<DirectoryEntry> = Vec::with_capacity(count);
    for _ in 0..count {
        let length = usize::from(cursor.u16()?);
        let raw = cursor.take(length)?;
        let path = std::str::from_utf8(raw)
            .map_err(|_| IndexError::UnsafePath(String::from_utf8_lossy(raw).into_owned()))?
            .to_owned();
        if !safe_directory(&path) {
            return Err(IndexError::UnsafePath(path));
        }
        if directories.last().is_some_and(|last| last.path >= path) {
            return Err(IndexError::Unsorted(path));
        }
        let files = cursor.u32()?;
        let size = cursor.u64()?;
        let digest = cursor.digest()?;
        let shard = if version == PACKED_VERSION {
            let digest = cursor.digest()?;
            let bytes = cursor.u32()?;
            Some(ShardRef { digest, bytes })
        } else {
            None
        };
        directories.push(DirectoryEntry {
            path,
            files,
            bytes: size,
            digest,
            shard,
        });
    }
    if cursor.at != bytes.len() {
        return Err(IndexError::TrailingBytes);
    }
    let files: u64 = directories.iter().map(|entry| u64::from(entry.files)).sum();
    let size: u64 = directories.iter().map(|entry| entry.bytes).sum();
    if files != u64::from(total_files) || size != total_bytes {
        return Err(IndexError::Totals);
    }
    Ok(ContentIndex {
        total_files,
        total_bytes,
        release,
        directories,
    })
}
