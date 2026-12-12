//! The desktop launcher's install-time "XSB" small-file packs
//! (`launcher/crates/xlqy-launcher-core/src/xsb/mod.rs` has the format).
//!
//! Small files the client reads at startup (skill icons, HUD pieces,
//! cursors, damage digits) are also stored, byte for byte, in a few packs
//! listed in `xsb/index.txt`. A listed file is served from its pack (one
//! read for the whole family) and decoded exactly like the loose file; any
//! other file, a missing or invalid pack, or a member missing from its pack
//! leaves the request to the loose file.

// Only the browser/Electron reader (and tests) read XSB files.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use std::collections::HashMap;
use std::sync::Arc;

/// `assets/`-relative path of the pack list.
pub const LIST_RELATIVE: &str = "xsb/index.txt";
/// The directory of the list and packs; never itself packed.
pub const DIR_PREFIX: &str = "xsb/";
/// The only list format this client reads.
const LIST_HEADER: &str = "xlqy-xsb 1";
const PACK_MAGIC: &[u8; 4] = b"XSB1";

/// Which pack (`assets/`-relative path) holds each listed file.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct XsbList {
    members: HashMap<String, Arc<str>>,
    packs: usize,
}

impl XsbList {
    /// `None` for another format version; unusable lines are skipped (a
    /// member line before any usable `pack` line, a pack with a bad name).
    pub fn parse(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        if lines.next()?.trim() != LIST_HEADER {
            return None;
        }
        let mut list = Self::default();
        let mut pack: Option<Arc<str>> = None;
        for line in lines.map(str::trim).filter(|line| !line.is_empty()) {
            if let Some(name) = line.strip_prefix("pack ") {
                pack = pack_name_ok(name).then(|| Arc::from(format!("{DIR_PREFIX}{name}")));
                list.packs += usize::from(pack.is_some());
            } else if let Some(pack) = pack.as_ref().filter(|_| member_path_ok(line)) {
                list.members.insert(line.to_owned(), Arc::clone(pack));
            }
        }
        Some(list)
    }

    /// The pack (`assets/`-relative) holding `relative`, if it is listed.
    pub fn pack_of(&self, relative: &str) -> Option<&Arc<str>> {
        self.members.get(relative)
    }

    pub fn len(&self) -> usize {
        self.members.len()
    }

    pub fn packs(&self) -> usize {
        self.packs
    }
}

/// `<name>.xsb` of ASCII letters, digits, `-` and `_`.
fn pack_name_ok(name: &str) -> bool {
    name.strip_suffix(".xsb").is_some_and(|stem| {
        !stem.is_empty()
            && stem
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    })
}

/// A plain relative path outside `xsb/` (see the launcher's `safe_member_path`).
fn member_path_ok(path: &str) -> bool {
    !path.starts_with(DIR_PREFIX)
        && !path.starts_with('/')
        && !path
            .chars()
            .any(|c| matches!(c, '\\' | '%' | '?' | '#' | ':') || c.is_control())
        && path
            .split('/')
            .all(|segment| !segment.is_empty() && segment != "." && segment != "..")
}

/// One pack's member table over its bytes.
#[derive(Debug)]
pub struct XsbPack {
    bytes: Arc<Vec<u8>>,
    members: HashMap<String, (usize, usize)>,
}

impl XsbPack {
    /// Parse the table of `bytes`; `Err` for a malformed pack.
    pub fn parse(bytes: Arc<Vec<u8>>) -> Result<Self, &'static str> {
        let mut at = 0usize;
        let data = bytes.as_slice();
        let mut take = |n: usize| -> Result<&[u8], &'static str> {
            let end = at
                .checked_add(n)
                .filter(|end| *end <= data.len())
                .ok_or("truncated pack")?;
            let slice = &data[at..end];
            at = end;
            Ok(slice)
        };
        if take(4)? != PACK_MAGIC {
            return Err("not an XSB pack");
        }
        let count = u32::from_le_bytes(take(4)?.try_into().map_err(|_| "count")?) as usize;
        let mut table = Vec::with_capacity(count.min(1 << 16));
        for _ in 0..count {
            let len = u16::from_le_bytes(take(2)?.try_into().map_err(|_| "len")?) as usize;
            let path = std::str::from_utf8(take(len)?)
                .map_err(|_| "member path")?
                .to_owned();
            let offset = u32::from_le_bytes(take(4)?.try_into().map_err(|_| "offset")?) as usize;
            let size = u32::from_le_bytes(take(4)?.try_into().map_err(|_| "size")?) as usize;
            table.push((path, offset, size));
        }
        let base = at;
        let mut members = HashMap::with_capacity(table.len());
        for (path, offset, size) in table {
            let start = base.checked_add(offset).ok_or("member out of range")?;
            let end = start
                .checked_add(size)
                .filter(|end| *end <= bytes.len())
                .ok_or("member out of range")?;
            members.insert(path, (start, end));
        }
        Ok(Self { bytes, members })
    }

    /// The bytes of member `relative`.
    #[cfg(test)]
    pub fn member(&self, relative: &str) -> Option<&[u8]> {
        let &(start, end) = self.members.get(relative)?;
        Some(&self.bytes[start..end])
    }

    /// Every member's path and bytes.
    pub fn members(&self) -> impl Iterator<Item = (&str, &[u8])> {
        self.members
            .iter()
            .map(|(path, &(start, end))| (path.as_str(), &self.bytes[start..end]))
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.members.len()
    }
}

#[cfg(test)]
mod real_art_tests;
#[cfg(test)]
mod tests;
