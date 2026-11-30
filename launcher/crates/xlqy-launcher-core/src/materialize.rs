//! Build a version tree from a manifest (design §3.7 client planning, §4.5).
//!
//! Files whose SHA-256 exists in an installed version are reused by content
//! hash (rename/move never downloads); everything else is assembled from
//! the blobs that hold its segments. Segments of a changed large file that
//! are byte-identical to a segment of an installed file (same blob, offset,
//! length; FastCDC keeps them stable) are copied from the local file, so a
//! small edit to a chunked file downloads only the blobs of changed chunks.
//! The finished tree is verified in full.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use anyhow::{Context, Result};
use xlqy_dist_core::blob::decode_blob;
use xlqy_dist_core::model::{BlobRef, EntryKind, Manifest};
use xlqy_dist_core::Hash;

use crate::download::cached_path;
use crate::error::{fail, Classify, Kind};
use crate::fsutil::{reuse_file, set_installed_mode, ReuseMethod};

/// Content-hash index over files of installed versions.
#[derive(Default)]
pub struct LocalIndex {
    by_hash: HashMap<Hash, (PathBuf, u64, u16)>,
    /// (blob sha256, offset in blob, length) -> (installed file, offset in file)
    segments: HashMap<(Hash, u64, u64), (PathBuf, u64)>,
}

/// (entry index, segment index) -> (local source file, offset in it)
pub type LocalSegments = BTreeMap<(usize, usize), (PathBuf, u64)>;

impl LocalIndex {
    /// Index `manifest`'s files as installed under `dir`.
    pub fn add(&mut self, dir: &Path, manifest: &Manifest) {
        for e in manifest.entries.iter().filter(|e| e.kind == EntryKind::File) {
            if let Some(sha) = e.sha256 {
                self.by_hash
                    .entry(sha)
                    .or_insert_with(|| (local_path(dir, &e.path), e.size, e.mode));
            }
            if e.segments.len() > 1 {
                let mut file_offset = 0;
                for s in &e.segments {
                    let key = (manifest.blobs[s.blob_index as usize].sha256, s.offset, s.length);
                    self.segments
                        .entry(key)
                        .or_insert_with(|| (local_path(dir, &e.path), file_offset));
                    file_offset += s.length;
                }
            }
        }
    }
}

/// Install-tree path (manifest paths are `/`-separated and validated).
pub fn local_path(dir: &Path, rel: &str) -> PathBuf {
    rel.split('/').fold(dir.to_path_buf(), |p, c| p.join(c))
}

#[derive(Debug, Default)]
pub struct Plan {
    /// entry index -> source file in an installed version
    pub reuse: BTreeMap<usize, PathBuf>,
    /// entry indices assembled from blobs (and local segments)
    pub fetch: BTreeSet<usize>,
    /// segments of `fetch` files copied from installed files
    pub local: LocalSegments,
}

impl Plan {
    /// Blobs holding segments that are not available locally.
    pub fn blob_indices(&self, m: &Manifest) -> BTreeSet<u32> {
        let mut out = BTreeSet::new();
        for &i in &self.fetch {
            for (k, s) in m.entries[i].segments.iter().enumerate() {
                if !self.local.contains_key(&(i, k)) {
                    out.insert(s.blob_index);
                }
            }
        }
        out
    }
    pub fn blobs(&self, m: &Manifest) -> Vec<BlobRef> {
        self.blob_indices(m)
            .into_iter()
            .map(|i| m.blobs[i as usize].clone())
            .collect()
    }
}

/// Decide, per file, reuse vs. download. Reuse requires the local file to
/// still have the expected size (content is verified after staging).
pub fn plan(m: &Manifest, index: &LocalIndex) -> Plan {
    let mut plan = Plan::default();
    for (i, e) in m.entries.iter().enumerate() {
        if e.kind != EntryKind::File {
            continue;
        }
        let local = e.sha256.and_then(|sha| index.by_hash.get(&sha));
        match local {
            Some((path, size, _)) if fs::metadata(path).is_ok_and(|md| md.len() == *size) => {
                plan.reuse.insert(i, path.clone());
            }
            _ => {
                plan.fetch.insert(i);
                for (k, s) in e.segments.iter().enumerate() {
                    let key = (m.blobs[s.blob_index as usize].sha256, s.offset, s.length);
                    if let Some((path, offset)) = index.segments.get(&key) {
                        let fits = fs::metadata(path).is_ok_and(|md| md.len() >= offset + s.length);
                        if fits {
                            plan.local.insert((i, k), (path.clone(), *offset));
                        }
                    }
                }
            }
        }
    }
    plan
}

/// Copy locally available segments into their (pre-sized) target files.
pub fn write_local_segments(dir: &Path, m: &Manifest, local: &LocalSegments) -> Result<()> {
    use std::io::{Read, Seek, SeekFrom};
    for (&(i, k), (src, src_offset)) in local {
        let e = &m.entries[i];
        let file_offset: u64 = e.segments[..k].iter().map(|s| s.length).sum();
        let mut buf = vec![0u8; e.segments[k].length as usize];
        let mut f = fs::File::open(src).with_context(|| format!("open {}", src.display()))?;
        f.seek(SeekFrom::Start(*src_offset))?;
        f.read_exact(&mut buf)?;
        let out = fs::OpenOptions::new().write(true).open(local_path(dir, &e.path))?;
        write_at(&out, &buf, file_offset)?;
    }
    Ok(())
}

/// Create directories and symlinks, reuse files and pre-create files to be
/// written. Entries are path-sorted, so parents come before children.
pub fn prepare_tree(dir: &Path, m: &Manifest, plan: &Plan) -> Result<BTreeMap<ReuseMethodKey, usize>> {
    fs::create_dir_all(dir).kind(Kind::Permission)?;
    let mut methods = BTreeMap::new();
    for (i, e) in m.entries.iter().enumerate() {
        let path = local_path(dir, &e.path);
        match e.kind {
            EntryKind::Dir => fs::create_dir_all(&path)?,
            EntryKind::File => {
                if let Some(src) = plan.reuse.get(&i) {
                    let link_ok = plan_mode_matches(src, e.mode);
                    let method = reuse_file(src, &path, link_ok)?;
                    *methods.entry(ReuseMethodKey(method as u8)).or_insert(0) += 1;
                } else {
                    let f = fs::File::create(&path)
                        .with_context(|| format!("create {}", path.display()))?;
                    f.set_len(e.size)?;
                }
            }
            EntryKind::Symlink => {
                make_symlink(e.link_target.as_deref().context("symlink target")?, &path)?;
            }
        }
    }
    Ok(methods)
}

/// `ReuseMethod` as an ordered map key (for reporting).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ReuseMethodKey(pub u8);

impl ReuseMethodKey {
    pub fn name(self) -> &'static str {
        match self.0 {
            x if x == ReuseMethod::Clone as u8 => "clone",
            x if x == ReuseMethod::HardLink as u8 => "hardlink",
            _ => "copy",
        }
    }
}

fn plan_mode_matches(src: &Path, mode: u16) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let installed = u32::from(mode) & 0o555 | 0o444;
        fs::metadata(src).is_ok_and(|m| m.permissions().mode() & 0o777 == installed)
    }
    #[cfg(not(unix))]
    {
        let _ = (src, mode);
        true
    }
}

/// (entry index, offset in file, offset in decoded blob, length)
type SegmentWrite = (usize, u64, u64, u64);

/// Decode each needed blob from `cache` once and write its segments into
/// the files in `targets` (positional writes; files were pre-sized).
/// Segments listed in `skip` (written from local files) are left alone.
pub fn write_from_blobs(
    dir: &Path,
    m: &Manifest,
    targets: &BTreeSet<usize>,
    skip: &LocalSegments,
    cache: &Path,
    threads: usize,
) -> Result<()> {
    let mut work: BTreeMap<u32, Vec<SegmentWrite>> = BTreeMap::new();
    for &i in targets {
        let mut file_offset = 0;
        for (k, s) in m.entries[i].segments.iter().enumerate() {
            if !skip.contains_key(&(i, k)) {
                work.entry(s.blob_index)
                    .or_default()
                    .push((i, file_offset, s.offset, s.length));
            }
            file_offset += s.length;
        }
    }
    let jobs: Vec<(u32, Vec<SegmentWrite>)> = work.into_iter().collect();
    let next = AtomicUsize::new(0);
    let error: Mutex<Option<anyhow::Error>> = Mutex::new(None);
    std::thread::scope(|scope| {
        for _ in 0..threads.clamp(1, 16) {
            scope.spawn(|| loop {
                let n = next.fetch_add(1, Ordering::Relaxed);
                let Some((blob_index, segs)) = jobs.get(n) else {
                    return;
                };
                if error.lock().map(|e| e.is_some()).unwrap_or(true) {
                    return;
                }
                if let Err(e) = write_blob(dir, m, *blob_index, segs, cache) {
                    error.lock().unwrap().get_or_insert(e);
                    return;
                }
            });
        }
    });
    match error.into_inner().unwrap_or_else(|p| p.into_inner()) {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

fn write_blob(
    dir: &Path,
    m: &Manifest,
    blob_index: u32,
    segs: &[SegmentWrite],
    cache: &Path,
) -> Result<()> {
    let blob = &m.blobs[blob_index as usize];
    let stored = fs::read(cached_path(cache, &blob.sha256))
        .map_err(|e| fail(Kind::Integrity, format!("cached blob missing: {e}")))?;
    let decoded = decode_blob(&stored, blob).kind(Kind::Integrity)?;
    for &(entry, file_offset, blob_offset, length) in segs {
        let path = local_path(dir, &m.entries[entry].path);
        let file = fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .with_context(|| format!("open {}", path.display()))?;
        let bytes = &decoded[blob_offset as usize..(blob_offset + length) as usize];
        write_at(&file, bytes, file_offset)?;
    }
    Ok(())
}

fn write_at(file: &fs::File, mut bytes: &[u8], mut offset: u64) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileExt;
        let _ = &mut bytes;
        let _ = &mut offset;
        file.write_all_at(bytes, offset)
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::FileExt;
        while !bytes.is_empty() {
            let n = file.seek_write(bytes, offset)?;
            bytes = &bytes[n..];
            offset += n as u64;
        }
        Ok(())
    }
}

/// Apply read-only / executable modes (after verification).
pub fn finish_tree(dir: &Path, m: &Manifest) -> Result<()> {
    for e in m.entries.iter().filter(|e| e.kind == EntryKind::File) {
        set_installed_mode(&local_path(dir, &e.path), e.mode)?;
    }
    Ok(())
}

pub fn make_symlink(target: &str, path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, path)
            .with_context(|| format!("symlink {}", path.display()))
    }
    #[cfg(windows)]
    {
        let _ = target;
        Err(fail(
            Kind::Internal,
            format!("symlinks are not supported on Windows installs: {}", path.display()),
        ))
    }
}
