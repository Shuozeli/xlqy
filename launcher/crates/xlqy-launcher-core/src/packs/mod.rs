//! Whether the packs made at install time ([`crate::xsf`], [`crate::xsb`])
//! still are the ones that were written, and making them again when not.
//!
//! The game can do without them (it reads the pictures they were made from),
//! but a damaged pack may show a wrong picture. Each folder of packs has a
//! list beside it, `sums.txt`, written last:
//!
//! ```text
//! xlqy-sums 1 made 2365                          how, and how many files
//! <sha256> <size> <last change, ns> <path>       one line for each file
//! ```
//!
//! Hashing takes too long for every start on a hard disk (the packs of 3.0
//! are 630 MB in 2,900 files), so there are three looks ([`Look`]):
//!
//! - every start compares names, sizes and times of change, which needs only
//!   the directory listings. A file with another time is hashed;
//! - the first start after an update, and after a game that did not end
//!   properly or reported a pack it could not read, hashes everything
//!   ([`before_launch`]);
//! - 验证并修复 also makes packs anew that an older launcher made.
//!
//! An older launcher wrote no list. Making its packs again would read 26,000
//! pictures, so they are taken over once when each is whole (`shape.rs`).

mod carry;
mod shape;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use anyhow::{Context, Result};
use sha2::{Digest, Sha256};

use crate::error::{fail, kind_of, Kind};
use crate::fsutil::{remove_file, remove_tree, rename_retry, write_durable};
use crate::launch::CONTENT_SUBDIR;
use crate::layout::Layout;
use crate::progress::{Phase, Progress};
use crate::running::{running_versions, take_game_notes};
use crate::{xsb, xsf};
pub(crate) use carry::carry_over;
use shape::Kind as Shape;

/// The list of a folder of packs; the game does not read it.
pub const SUMS_FILE: &str = "sums.txt";
const SUMS_HEADER: &str = "xlqy-sums 1";
const INDEX_FILE: &str = "index.txt";
const OLD_LAUNCHER: &str = "made by an older launcher";

/// How closely [`restore`] looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// Names, sizes and times of change.
    Quick,
    /// Every byte.
    Bytes,
    /// Every byte, and packs of an older launcher are made anew.
    Repair,
}

/// A folder of packs.
struct Folder {
    /// Below the content root.
    path: &'static str,
    shape: Shape,
    /// Whether a version has pictures for it.
    wanted: fn(&Path) -> bool,
}

const FOLDERS: [Folder; 3] = [
    Folder { path: xsf::XSF_DIR, shape: Shape::Sprites, wanted: xsf::has_sprites },
    Folder { path: xsf::MAPS_DIR, shape: Shape::Maps, wanted: xsf::has_map_images },
    Folder { path: xsb::XSB_DIR, shape: Shape::Small, wanted: xsb::has_assets },
];

#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    sha256: String,
    size: u64,
    /// Nanoseconds since 1970; 0 when the file system does not say.
    changed: u128,
}

/// The files by `/`-separated path.
struct Sums {
    /// Taken over from an older launcher.
    adopted: bool,
    files: BTreeMap<String, Entry>,
}

impl Sums {
    /// `None`: no list, or not a whole one.
    fn read(folder: &Path) -> Option<Self> {
        let text = fs::read_to_string(folder.join(SUMS_FILE)).ok()?;
        let mut lines = text.lines();
        let (how, count) = lines.next()?.strip_prefix(SUMS_HEADER)?.trim_start().split_once(' ')?;
        let files = lines
            .map(|line| {
                let mut fields = line.splitn(4, ' ');
                let (sha256, size, changed) = (fields.next()?, fields.next()?, fields.next()?);
                let entry = Entry { sha256: sha256.to_owned(), size: size.parse().ok()?, changed: changed.parse().ok()? };
                Some((fields.next()?.to_owned(), entry))
            })
            .collect::<Option<BTreeMap<_, _>>>()?;
        (count.parse() == Ok(files.len())).then(|| Self { adopted: how != "made", files })
    }

    fn write(&self, folder: &Path) -> Result<()> {
        let how = if self.adopted { "adopted" } else { "made" };
        let mut text = format!("{SUMS_HEADER} {how} {}\n", self.files.len());
        for (path, file) in &self.files {
            writeln!(text, "{} {} {} {path}", file.sha256, file.size, file.changed)?;
        }
        let temporary = folder.join(format!("{SUMS_FILE}.tmp"));
        fs::write(&temporary, text).with_context(|| format!("write {}", temporary.display()))?;
        rename_retry(&temporary, &folder.join(SUMS_FILE)).context("rename the list of sums")
    }
}

/// Size and time of change of every file below `folder`, from the directory
/// listings alone (on Windows no file is opened for them).
fn listing(folder: &Path) -> Result<BTreeMap<String, (u64, u128)>> {
    let mut found = BTreeMap::new();
    let mut open = vec![(folder.to_owned(), String::new())];
    while let Some((dir, prefix)) = open.pop() {
        for entry in fs::read_dir(&dir).with_context(|| format!("list {}", dir.display()))? {
            let entry = entry?;
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            let path = format!("{prefix}{name}");
            let data = entry.metadata()?;
            if data.is_dir() {
                open.push((entry.path(), format!("{path}/")));
            } else if path != SUMS_FILE && !path.ends_with(".tmp") {
                let changed = data.modified().ok().and_then(|at| at.duration_since(UNIX_EPOCH).ok());
                found.insert(path, (data.len(), changed.map_or(0, |at| at.as_nanos())));
            }
        }
    }
    Ok(found)
}

fn hash(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// Read every file of `sizes`, one after the other (a hard disk is slower
/// with several at once), and give its bytes to `each` until that names a
/// fault.
fn read_all(
    folder: &Path,
    sizes: &BTreeMap<String, u64>,
    progress: &Progress,
    mut each: impl FnMut(&str, &[u8]) -> Option<String>,
) -> Result<Option<String>> {
    progress.set_phase(Phase::Verifying);
    progress.reset(sizes.values().sum(), sizes.len() as u64);
    for (path, size) in sizes {
        if progress.cancelled() {
            return Err(fail(Kind::Cancelled, "checking the picture packs was cancelled"));
        }
        let Ok(bytes) = fs::read(folder.join(path)) else {
            return Ok(Some(format!("{path} cannot be read")));
        };
        if let Some(fault) = each(path, &bytes) {
            return Ok(Some(fault));
        }
        progress.add_bytes(*size);
    }
    Ok(None)
}

/// Write the list of packs that were just made. Without it they are taken
/// for those of an older launcher, so a failure is only logged.
pub(crate) fn seal(folder: &Path, log: &(dyn Fn(&str) + Sync)) {
    let result = listing(folder).and_then(|listed| {
        let mut files = BTreeMap::new();
        for (path, (size, changed)) in listed {
            let bytes = fs::read(folder.join(&path)).with_context(|| format!("read {path}"))?;
            files.insert(path, Entry { sha256: hash(&bytes), size, changed });
        }
        Sums { adopted: false, files }.write(folder)
    });
    if let Err(error) = result {
        log(&format!("packs: no list of sums: {error:#}"));
    }
}

/// Write the list for packs that have none, when all of them are whole.
fn adopt(folder: &Path, shape: Shape, progress: &Progress) -> Result<Option<String>> {
    let Some(packs) = fs::read_to_string(folder.join(INDEX_FILE)).ok().and_then(|index| shape.packs(&index)) else {
        return Ok(Some(format!("{INDEX_FILE} is missing or damaged")));
    };
    let listed = listing(folder)?;
    if let Some(missing) = packs.iter().find(|pack| !listed.contains_key(*pack)) {
        return Ok(Some(format!("{missing} is missing")));
    }
    let sizes = listed.iter().map(|(path, (size, _))| (path.clone(), *size)).collect();
    let mut files = BTreeMap::new();
    let fault = read_all(folder, &sizes, progress, |path, bytes| {
        if path != INDEX_FILE && !shape.whole(bytes) {
            return Some(format!("{path} is damaged"));
        }
        let (size, changed) = listed[path];
        files.insert(path.to_owned(), Entry { sha256: hash(bytes), size, changed });
        None
    })?;
    if fault.is_none() {
        Sums { adopted: true, files }.write(folder)?;
    }
    Ok(fault)
}

/// What is wrong with a folder of packs, `None` when nothing is.
fn fault(folder: &Path, shape: Shape, look: Look, progress: &Progress) -> Result<Option<String>> {
    if !folder.join(INDEX_FILE).is_file() {
        return Ok(Some(format!("{INDEX_FILE} is missing")));
    }
    let sums = Sums::read(folder);
    if look == Look::Repair && sums.as_ref().is_none_or(|sums| sums.adopted) {
        return Ok(Some(OLD_LAUNCHER.to_owned()));
    }
    let Some(mut sums) = sums else {
        return adopt(folder, shape, progress);
    };
    let listed = listing(folder)?;
    let mut sizes = BTreeMap::new();
    let mut moved = false;
    for (path, file) in &mut sums.files {
        match listed.get(path) {
            None => return Ok(Some(format!("{path} is missing"))),
            Some((size, _)) if *size != file.size => return Ok(Some(format!("{path} has another size"))),
            Some((_, changed)) if *changed != file.changed => {
                moved = true;
                file.changed = *changed;
            }
            Some(_) if look == Look::Quick => continue,
            Some(_) => {}
        }
        sizes.insert(path.clone(), file.size);
    }
    if sizes.is_empty() {
        return Ok(None);
    }
    let fault = read_all(folder, &sizes, progress, |path, bytes| {
        (hash(bytes) != sums.files[path].sha256).then(|| format!("{path} is damaged"))
    })?;
    if fault.is_none() && moved {
        sums.write(folder)?;
    }
    Ok(fault)
}

/// Check the packs of a version and make those again that are missing or
/// damaged. `Err` only when cancelled or when a folder cannot be listed,
/// written or removed; the game can start all the same.
pub fn restore(
    version_dir: &Path,
    look: Look,
    threads: usize,
    progress: &Progress,
    log: &(dyn Fn(&str) + Sync),
) -> Result<()> {
    let content = version_dir.join(CONTENT_SUBDIR);
    for Folder { path, shape, wanted } in FOLDERS {
        let folder = content.join(path);
        if !wanted(version_dir) {
            continue;
        }
        if let Some(fault) = fault(&folder, shape, look, progress)? {
            log(&format!("{path}: {fault}; making the packs again"));
            // The game goes by the list: without it no pack is read.
            remove_file(&folder.join(INDEX_FILE))?;
            remove_tree(&folder)?;
        }
    }
    xsf::optimize_missing(version_dir, threads, progress, log)?;
    if xsb::has_assets(version_dir) && !xsb::index_path(version_dir).is_file() {
        xsb::pack_version(version_dir, progress, log)?;
    }
    Ok(())
}

/// The file that asks the next start for a look at every byte.
fn due_file(layout: &Layout) -> PathBuf {
    layout.state_dir().join("check-packs")
}

/// Let the next start look at every byte.
pub(crate) fn check_all_next(layout: &Layout, why: &str) {
    layout.log(&format!("packs: all are checked at the next start ({why})"));
    if let Err(error) = write_durable(&due_file(layout), format!("{why}\n").as_bytes()) {
        layout.log(&format!("packs: not noted: {error:#}"));
    }
}

/// Whether the coming start has to look at everything: after an update, a
/// game that did not end properly or a check that was cancelled. The caller
/// holds the launcher lock.
pub(crate) fn all_due(layout: &Layout, version_dir: &Path) -> bool {
    if !running_versions(layout).is_empty() {
        return false;
    }
    if let Some(note) = take_game_notes(version_dir, |note| check_all_next(layout, note)) {
        layout.log(&format!("the last game ended with \"{note}\""));
    }
    due_file(layout).exists()
}

/// The check before a start. The caller holds the launcher lock. Nothing is
/// touched while another game window reads the packs. A problem never stops
/// the start: a cancel only leaves the work for the next one.
pub(crate) fn before_launch(layout: &Layout, version_dir: &Path, threads: usize, progress: &Progress) {
    if !running_versions(layout).is_empty() {
        return;
    }
    let look = if all_due(layout, version_dir) { Look::Bytes } else { Look::Quick };
    check(layout, version_dir, look, threads, progress);
}

/// [`restore`] with what follows from it.
pub(crate) fn check(layout: &Layout, version_dir: &Path, look: Look, threads: usize, progress: &Progress) {
    let log = |line: &str| layout.log(line);
    match restore(version_dir, look, threads, progress, &log) {
        Ok(()) if look == Look::Quick => {}
        Ok(()) => {
            let _ = remove_file(&due_file(layout));
        }
        Err(error) if kind_of(&error) == Kind::Cancelled => layout.log("packs: check cancelled"),
        Err(error) => layout.log(&format!("packs: {error:#}")),
    }
}

#[cfg(test)]
mod tests;
