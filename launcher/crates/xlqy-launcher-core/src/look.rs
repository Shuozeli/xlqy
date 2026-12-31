//! The look at the files of a version before the game starts.
//!
//! 3.0 has 93,000 files in 700 folders. On a cold hard disk it takes 40 s to
//! ask for the size of each and still 11 s to read the listing of each folder.
//! So there are two looks:
//!
//! - every start checks the files of the program itself (everything outside
//!   `content/`) by name and size, and for the pictures and data only whether
//!   a folder changed. Adding, removing or renaming a file changes the time
//!   of its folder;
//! - when a folder changed, when nothing is known about a version (after an
//!   install, an update or a move), and after a game that did not end
//!   properly, all files are checked by name and size, with progress.
//!
//! What the ordinary look cannot see is a picture or data file that was
//! shortened in its place.
//!
//! `state/folders.txt`, written after a look at all files found nothing:
//!
//! ```text
//! xlqy-folders 1 <build> <SHA-256 of the manifest> <count>
//! <last change, ns> <path>
//! ```

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::UNIX_EPOCH;

use anyhow::Result;
use xlqy_dist_core::hex_hash;
use xlqy_dist_core::model::{EntryKind, Manifest};

use crate::error::{fail, Kind};
use crate::fsutil::{remove_file, write_durable};
use crate::launch::CONTENT_SUBDIR;
use crate::layout::Layout;
use crate::materialize::local_path;
use crate::progress::Progress;
use crate::state::Installed;
use crate::verify::verify_sizes;
use crate::xbp;

const HEADER: &str = "xlqy-folders 1";
const THREADS: usize = 4;

/// What a look came to when it found nothing wrong.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Seen {
    /// The program and the times of the folders.
    Program,
    /// All files; the times of the folders from before, `None` when they
    /// cannot be told.
    All(Option<String>),
    /// The program; the player did not wait for the rest.
    Cancelled,
}

impl Seen {
    pub(crate) fn name(&self) -> &'static str {
        match self {
            Self::Program => "program and folders",
            Self::All(_) => "all files",
            Self::Cancelled => "program, the rest was cancelled",
        }
    }
}

/// Look at the version; `Err` ([`Kind::Integrity`]) names a missing file or
/// one with another size.
pub(crate) fn before_start(
    layout: &Layout,
    current: &Installed,
    m: &Manifest,
    all: bool,
    progress: &Progress,
) -> Result<Seen> {
    let dir = layout.version_dir(current.build_seq);
    let sound = |wanted: &(dyn Fn(&str) -> bool + Sync), progress: Option<&Progress>| {
        match verify_sizes(&dir, m, THREADS, progress, wanted).first() {
            Some(bad) => Err(fail(Kind::Integrity, format!("{}: {} (run 验证并修复)", bad.path, bad.reason))),
            None => Ok(()),
        }
    };
    sound(&|path| !in_content(path), None)?;
    if !all && unchanged(layout, current, &dir) {
        return Ok(Seen::Program);
    }
    let times = times(&dir, current, m);
    let content = m.entries.iter().filter(|e| in_content(&e.path));
    progress.reset(content.map(|e| e.size).sum(), 0);
    sound(&in_content, Some(progress))?;
    if progress.cancelled() {
        return Ok(Seen::Cancelled);
    }
    if let Some(picture) = xbp::first_missing(&dir)? {
        return Err(fail(Kind::Integrity, format!("{picture}: not made (run 验证并修复)")));
    }
    Ok(Seen::All(times))
}

/// Note the times of the folders after a look at all files. The caller holds
/// the launcher lock and is done with the packs. Without the note, also when
/// a folder changed meanwhile, the next start looks at all files again.
pub(crate) fn remember(layout: &Layout, current: &Installed, m: &Manifest, seen: &Seen) {
    let Seen::All(before) = seen else {
        return;
    };
    let dir = layout.version_dir(current.build_seq);
    let written = match before {
        Some(text) if times_follow(&dir) && times(&dir, current, m).as_ref() == Some(text) => {
            write_durable(&file(layout), text.as_bytes())
        }
        _ => remove_file(&file(layout)),
    };
    if let Err(error) = written {
        layout.log(&format!("folders not noted: {error:#}"));
    }
}

fn file(layout: &Layout) -> PathBuf {
    layout.state_dir().join("folders.txt")
}

fn in_content(path: &str) -> bool {
    path.strip_prefix(CONTENT_SUBDIR).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

fn header(current: &Installed) -> String {
    format!("{HEADER} {} {}", current.build_seq, hex_hash(&current.manifest_sha256))
}

fn times(dir: &Path, current: &Installed, m: &Manifest) -> Option<String> {
    let folders = folders(dir, m)?;
    let mut text = format!("{} {}\n", header(current), folders.len());
    for folder in &folders {
        writeln!(text, "{} {folder}", changed(&local_path(dir, folder))?).ok()?;
    }
    Some(text)
}

/// Every folder of the content with files of the release or pictures made
/// from them, and the folders above. The packs have their own check.
fn folders(dir: &Path, m: &Manifest) -> Option<BTreeSet<String>> {
    let mut found = BTreeSet::new();
    let mut add = |mut path: &str| {
        while !path.is_empty() && found.insert(path.to_owned()) {
            path = path.rsplit_once('/').map_or("", |(above, _)| above);
        }
    };
    for entry in m.entries.iter().filter(|entry| in_content(&entry.path)) {
        match entry.kind {
            EntryKind::Dir => add(&entry.path),
            _ => add(entry.path.rsplit_once('/').map_or("", |(folder, _)| folder)),
        }
    }
    for folder in xbp::folders(dir).ok()? {
        add(&folder);
    }
    Some(found)
}

fn changed(folder: &Path) -> Option<u128> {
    let data = fs::symlink_metadata(folder).ok().filter(fs::Metadata::is_dir)?;
    Some(data.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_nanos())
}

/// Whether every folder still has the time that was noted for this version.
fn unchanged(layout: &Layout, current: &Installed, dir: &Path) -> bool {
    let Ok(text) = fs::read_to_string(file(layout)) else {
        return false;
    };
    let mut lines = text.lines();
    let count = lines.next().and_then(|line| line.strip_prefix(&header(current))?.trim_start().parse().ok());
    let Some(folders) = lines
        .map(|line| line.split_once(' ').and_then(|(time, path)| Some((time.parse().ok()?, path))))
        .collect::<Option<Vec<(u128, &str)>>>()
    else {
        return false;
    };
    if folders.is_empty() || count != Some(folders.len()) {
        return false;
    }
    let (next, same) = (AtomicUsize::new(0), AtomicBool::new(true));
    std::thread::scope(|scope| {
        for _ in 0..THREADS {
            scope.spawn(|| {
                while let Some((time, path)) = folders.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if !same.load(Ordering::Relaxed) || changed(&local_path(dir, path)) != Some(*time) {
                        same.store(false, Ordering::Relaxed);
                        return;
                    }
                }
            });
        }
    });
    same.into_inner()
}

/// Whether this disk gives a folder a new time when a file comes or goes:
/// exFAT, for one, does not.
fn times_follow(dir: &Path) -> bool {
    let probe = dir.join(".folder-times");
    let before = changed(dir);
    let made = fs::write(&probe, b"").is_ok();
    let after = changed(dir);
    let _ = fs::remove_file(&probe);
    made && before.is_some() && before != after
}
