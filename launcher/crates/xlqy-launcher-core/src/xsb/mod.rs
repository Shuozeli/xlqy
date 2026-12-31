//! Install-time "XSB" small-file packs (docs/design/local-first-precompute.md,
//! item 5).
//!
//! The desktop client reads hundreds of small images at startup (skill
//! icons, HUD and cursor pieces, damage digits), one read each. Right after
//! an install (or a repair) has verified the version tree, this step copies
//! the small files of a few families ([`FAMILIES`]) into a handful of packs,
//! so startup does a few reads instead of hundreds:
//!
//! ```text
//! content/assets/xsb/<family>.xsb   one pack per family
//! content/assets/xsb/index.txt      written last
//! content/assets/xsb/sums.txt       afterwards, for the checks (`packs`)
//! ```
//!
//! Members are the installed files' bytes, unchanged: the client decodes them
//! exactly as it decodes the loose files, so its pixels are identical. (The
//! cost being removed is the per-file read; the decoding already runs in the
//! browser's image worker.)
//!
//! All integers are little-endian.
//!
//! **Pack** (`.xsb`): `XSB1` | u32 count | count x (u16 len | UTF-8
//! `assets/`-relative path | u32 offset | u32 len), sorted by path | member
//! bytes. `offset` counts from the end of the table.
//!
//! **List** (`index.txt`): [`INDEX_HEADER`], then for each pack a line
//! `pack <file name>` followed by its members' paths, one per line. The
//! client reads a listed path from its pack and any other path as its own
//! file.
//!
//! The step is an optimisation only: a family that fails is logged and left
//! out, a failure of the whole step is logged and the install goes on, and
//! only a cancel stops the install. Extra files are ignored by
//! [`crate::verify::verify_tree`]; the tree lives and dies with its version
//! directory. A repair rebuilds the packs, since it may have replaced a
//! member's file.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{bail, Context, Result};

use crate::error::{fail, kind_of, Kind};
use crate::fsutil::{remove_tree, rename_retry};
use crate::launch::CONTENT_SUBDIR;
use crate::progress::{Phase, Progress};

/// Output, relative to the content root.
pub const XSB_DIR: &str = "assets/xsb";
pub const INDEX_FILE: &str = "index.txt";
/// First line of `index.txt`; the client ignores a list with another one.
pub const INDEX_HEADER: &str = "xlqy-xsb 1";
pub const PACK_MAGIC: &[u8; 4] = b"XSB1";
/// Largest pack: a family past it is split (`<name>-2.xsb`, ...).
pub const MAX_PACK_BYTES: u64 = 16 * 1024 * 1024;

/// How a family's files are split into packs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grouping {
    /// One pack, `<name>.xsb`.
    One,
    /// One pack per subdirectory of `dir`, `<name>-<subdirectory>.xsb`
    /// (files directly in `dir` are left loose).
    BySubdir,
    /// One pack per frame set `<stem>_f<digits>.<ext>`, `<name>-<stem>.xsb`.
    ByFrameSet,
}

/// A group of small files read together.
#[derive(Clone, Copy, Debug)]
pub struct Family {
    pub name: &'static str,
    /// `assets/`-relative directory, ending in `/`.
    pub dir: &'static str,
    /// Whether files in subdirectories of `dir` belong too.
    pub recursive: bool,
    pub grouping: Grouping,
    /// Files larger than this stay loose (large images are few and read on
    /// demand; packing them would only make the startup reads bigger).
    pub max_file_bytes: u64,
    /// File name suffix every member has.
    pub suffix: &'static str,
}

/// The families of the client's startup reads (measured in
/// docs/design/local-first-precompute.md §8).
pub const FAMILIES: &[Family] = &[
    // Every skill icon is requested when the HUD starts.
    Family {
        name: "skill-icons",
        dir: "skills/",
        recursive: false,
        grouping: Grouping::One,
        max_file_bytes: 64 * 1024,
        suffix: "_icon.png",
    },
    // Skill effect frame sets (and the cooldown sweep): a whole set is
    // preloaded for each quick-bar skill.
    Family {
        name: "fx",
        dir: "skills/",
        recursive: false,
        grouping: Grouping::ByFrameSet,
        max_file_bytes: 1024 * 1024,
        suffix: ".png",
    },
    // HUD frames, cursors, damage digits, task and dialogue pieces: one
    // pack per UI area.
    Family {
        name: "ui",
        dir: "ui/",
        recursive: true,
        grouping: Grouping::BySubdir,
        max_file_bytes: 64 * 1024,
        suffix: ".png",
    },
];

/// `name` with anything but ASCII letters, digits, `-` and `_` as `_`.
fn pack_stem(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// `<stem>` of a frame file `<stem>_f<digits>.<ext>`.
fn frame_set(file: &str) -> Option<&str> {
    let base = &file[..file.rfind('.')?];
    let (stem, number) = base.rsplit_once("_f")?;
    (!stem.is_empty() && !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
        .then_some(stem)
}

/// The pack a member of `family` goes into, or `None` to leave it loose.
fn pack_of(family: &Family, relative: &str) -> Option<String> {
    let rest = relative.strip_prefix(family.dir)?;
    match family.grouping {
        Grouping::One => Some(family.name.to_owned()),
        Grouping::BySubdir => {
            let (sub, _) = rest.split_once('/')?;
            Some(format!("{}-{}", family.name, pack_stem(sub)))
        }
        Grouping::ByFrameSet => {
            let file = rest.rsplit('/').next()?;
            Some(format!("{}-{}", family.name, pack_stem(frame_set(file)?)))
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct XsbReport {
    pub packs: usize,
    pub files: usize,
    pub bytes: u64,
    /// `<pack>: reason` of every pack left out after an error.
    pub failed: Vec<String>,
}

/// `assets/`-relative path a pack member may have: `/`-separated, no empty,
/// `.` or `..` segment, nothing a URL or a Windows path treats specially.
pub fn safe_member_path(raw: &str) -> bool {
    !raw.is_empty()
        && raw.len() <= u16::MAX as usize
        && !raw.starts_with('/')
        && !raw.chars().any(|c| {
            matches!(
                c,
                '\\' | '%' | '?' | '#' | ':' | '*' | '"' | '<' | '>' | '|'
            ) || c.is_control()
        })
        && raw
            .split('/')
            .all(|segment| !segment.is_empty() && segment != "." && segment != "..")
        && !raw.to_ascii_lowercase().ends_with(".json")
}

/// The members of `family` under `assets` with their sizes, by pack name
/// (without `.xsb`), sorted.
pub fn family_members(
    assets: &Path,
    family: &Family,
) -> Result<BTreeMap<String, Vec<(String, u64)>>> {
    let mut found: BTreeMap<String, Vec<(String, u64)>> = BTreeMap::new();
    let mut dirs = vec![(
        assets.join(family.dir.trim_end_matches('/')),
        family.dir.to_owned(),
    )];
    while let Some((dir, prefix)) = dirs.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e).with_context(|| format!("list {}", dir.display())),
        };
        for entry in entries {
            let entry = entry.with_context(|| format!("list {}", dir.display()))?;
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            // Symlinks are never followed (the client refuses them too).
            let kind = entry.file_type()?;
            if kind.is_dir() && family.recursive {
                dirs.push((entry.path(), format!("{prefix}{name}/")));
            } else if kind.is_file() && name.ends_with(family.suffix) {
                let relative = format!("{prefix}{name}");
                let size = entry.metadata()?.len();
                if size > family.max_file_bytes || !safe_member_path(&relative) {
                    continue;
                }
                if let Some(pack) = pack_of(family, &relative) {
                    found.entry(pack).or_default().push((relative, size));
                }
            }
        }
    }
    for members in found.values_mut() {
        members.sort();
    }
    Ok(found)
}

/// Split `members` into packs of at most `max` bytes of data (a single
/// larger member gets a pack of its own).
fn split(members: Vec<(String, u64)>, max: u64) -> Vec<Vec<(String, u64)>> {
    let mut packs: Vec<Vec<(String, u64)>> = Vec::new();
    let mut size = 0;
    for member in members {
        if packs.is_empty() || (size + member.1 > max && !packs.last().unwrap().is_empty()) {
            packs.push(Vec::new());
            size = 0;
        }
        size += member.1;
        packs.last_mut().unwrap().push(member);
    }
    packs
}

/// The bytes of one pack of `members` (read from `assets`).
pub fn encode_pack(
    assets: &Path,
    members: &[(String, u64)],
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<u8>> {
    let mut table = Vec::new();
    let mut data = Vec::new();
    table.extend_from_slice(PACK_MAGIC);
    table.extend_from_slice(
        &u32::try_from(members.len())
            .context("too many members")?
            .to_le_bytes(),
    );
    for (relative, _) in members {
        if cancelled() {
            return Err(fail(Kind::Cancelled, "image optimisation cancelled"));
        }
        let path = assets.join(relative);
        let bytes = fs::read(&path).with_context(|| format!("read {}", path.display()))?;
        let offset = u32::try_from(data.len()).context("pack too large")?;
        let len = u32::try_from(bytes.len()).context("member too large")?;
        table.extend_from_slice(
            &u16::try_from(relative.len())
                .context("path too long")?
                .to_le_bytes(),
        );
        table.extend_from_slice(relative.as_bytes());
        table.extend_from_slice(&offset.to_le_bytes());
        table.extend_from_slice(&len.to_le_bytes());
        data.extend_from_slice(&bytes);
    }
    table.extend_from_slice(&data);
    Ok(table)
}

/// `(path, bytes)` of every member of a pack; `Err` for a malformed pack.
pub fn decode_pack(bytes: &[u8]) -> Result<Vec<(String, &[u8])>> {
    let mut at = 0usize;
    let mut take = |n: usize| -> Result<&[u8]> {
        let end = at
            .checked_add(n)
            .filter(|end| *end <= bytes.len())
            .context("truncated pack")?;
        let slice = &bytes[at..end];
        at = end;
        Ok(slice)
    };
    if take(4)? != PACK_MAGIC {
        bail!("not an XSB pack");
    }
    let count = u32::from_le_bytes(take(4)?.try_into()?) as usize;
    let mut table = Vec::with_capacity(count.min(1 << 16));
    for _ in 0..count {
        let len = u16::from_le_bytes(take(2)?.try_into()?) as usize;
        let path = std::str::from_utf8(take(len)?)
            .context("member path")?
            .to_owned();
        let offset = u32::from_le_bytes(take(4)?.try_into()?) as usize;
        let size = u32::from_le_bytes(take(4)?.try_into()?) as usize;
        table.push((path, offset, size));
    }
    let data = &bytes[at..];
    table
        .into_iter()
        .map(|(path, offset, size)| {
            let end = offset
                .checked_add(size)
                .filter(|end| *end <= data.len())
                .context("member out of range")?;
            Ok((path, &data[offset..end]))
        })
        .collect()
}

/// Write `bytes` to `<dir>/<name>` through a temporary name.
fn write_atomic(dir: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    let tmp = dir.join(format!("{name}.tmp"));
    fs::write(&tmp, bytes).with_context(|| format!("write {}", tmp.display()))?;
    rename_retry(&tmp, &dir.join(name)).with_context(|| format!("rename {name}"))?;
    Ok(())
}

/// Pack every family of `content` into `out` (normally
/// `content/assets/xsb`, which is replaced). Per-family errors are logged
/// and reported; `Err` means the step as a whole failed (or was cancelled,
/// [`Kind::Cancelled`]), and `out` is then removed.
pub fn pack_families(
    content: &Path,
    out: &Path,
    families: &[Family],
    progress: Option<&Progress>,
    log: &(dyn Fn(&str) + Sync),
) -> Result<XsbReport> {
    let result = pack_inner(content, out, families, progress, log);
    if result.is_err() {
        let _ = remove_tree(out);
    }
    result
}

fn pack_inner(
    content: &Path,
    out: &Path,
    families: &[Family],
    progress: Option<&Progress>,
    log: &(dyn Fn(&str) + Sync),
) -> Result<XsbReport> {
    let assets = content.join("assets");
    let cancelled = || progress.is_some_and(|p| p.cancelled());
    let mut planned = Vec::new();
    for family in families {
        match family_members(&assets, family) {
            Ok(packs) => planned.extend(
                packs
                    .into_iter()
                    .map(|(name, members)| (family.name, name, members)),
            ),
            Err(e) => log(&format!("xsb: {}: {e:#}; left loose", family.name)),
        }
    }
    remove_tree(out)?;
    fs::create_dir_all(out).with_context(|| format!("create {}", out.display()))?;
    if let Some(p) = progress {
        let bytes = planned
            .iter()
            .flat_map(|(_, _, m)| m.iter().map(|x| x.1))
            .sum();
        p.reset(bytes, planned.len() as u64);
    }
    let mut report = XsbReport::default();
    let mut index = format!("{INDEX_HEADER}\n");
    for (family, pack, members) in planned {
        let parts = split(members, MAX_PACK_BYTES);
        let many = parts.len() > 1;
        let mut lines = String::new();
        let mut written = Vec::new();
        let mut result = Ok(());
        for (i, part) in parts.iter().enumerate() {
            let name = if many && i > 0 {
                format!("{pack}-{}.xsb", i + 1)
            } else {
                format!("{pack}.xsb")
            };
            match encode_pack(&assets, part, &cancelled)
                .and_then(|bytes| write_atomic(out, &name, &bytes).map(|()| bytes.len()))
            {
                Ok(size) => {
                    lines.push_str(&format!("pack {name}\n"));
                    for (relative, _) in part {
                        lines.push_str(relative);
                        lines.push('\n');
                    }
                    report.bytes += size as u64;
                    report.files += part.len();
                    written.push(name);
                }
                Err(e) => {
                    result = Err(e);
                    break;
                }
            }
            if let Some(p) = progress {
                p.add_bytes(part.iter().map(|x| x.1).sum());
            }
        }
        match result {
            Ok(()) => {
                report.packs += written.len();
                index.push_str(&lines);
            }
            Err(e) if kind_of(&e) == Kind::Cancelled => return Err(e),
            Err(e) => {
                for name in written {
                    let _ = fs::remove_file(out.join(name));
                }
                log(&format!("xsb: {family} {pack}: {e:#}; left loose"));
                report.failed.push(format!("{pack}: {e:#}"));
            }
        }
        if let Some(p) = progress {
            p.blobs_done
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
    if cancelled() {
        return Err(fail(Kind::Cancelled, "image optimisation cancelled"));
    }
    write_atomic(out, INDEX_FILE, index.as_bytes())?;
    Ok(report)
}

/// The XSB list of an installed or staged version tree.
pub fn index_path(version_dir: &Path) -> PathBuf {
    version_dir
        .join(CONTENT_SUBDIR)
        .join(XSB_DIR)
        .join(INDEX_FILE)
}

/// Whether `version_dir` is a game content tree (has `assets/`).
pub fn has_assets(version_dir: &Path) -> bool {
    version_dir.join(CONTENT_SUBDIR).join("assets").is_dir()
}

/// The install/repair step: pack the small files of `version_dir`. Never
/// fails the caller except on cancel; every other problem is logged and the
/// client reads the loose files.
pub fn pack_version(
    version_dir: &Path,
    progress: &Progress,
    log: &(dyn Fn(&str) + Sync),
) -> Result<()> {
    if !has_assets(version_dir) {
        return Ok(());
    }
    progress.set_phase(Phase::Optimizing);
    let content = version_dir.join(CONTENT_SUBDIR);
    let started = Instant::now();
    match pack_families(
        &content,
        &content.join(XSB_DIR),
        FAMILIES,
        Some(progress),
        log,
    ) {
        Ok(r) => {
            crate::packs::seal(&content.join(XSB_DIR), log);
            log(&format!(
                "xsb: {} files in {} packs, {} bytes in {:.1} s ({} failed)",
                r.files,
                r.packs,
                r.bytes,
                started.elapsed().as_secs_f64(),
                r.failed.len()
            ));
            Ok(())
        }
        Err(e) if kind_of(&e) == Kind::Cancelled => Err(e),
        Err(e) => {
            log(&format!(
                "xsb: skipped ({e:#}); the client reads the loose files"
            ));
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests;
