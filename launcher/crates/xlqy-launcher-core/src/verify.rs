//! Tree verification (design §4.7): quick (kind + size, before a launch:
//! `look.rs`) or full (SHA-256 of every file, for staging and "验证并修复").

use std::fs;
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use sha2::{Digest, Sha256};
use xlqy_dist_core::model::{Entry, EntryKind, Manifest};
use xlqy_dist_core::Hash;

use crate::materialize::local_path;
use crate::progress::Progress;
use crate::sizes::unconfirmed;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mismatch {
    pub index: usize,
    pub path: String,
    pub reason: String,
}

/// Every manifest entry that is missing or differs under `dir`, sorted by
/// entry index. Extra files (e.g. `.inuse`) are ignored.
pub fn verify_tree(
    dir: &Path,
    m: &Manifest,
    full: bool,
    threads: usize,
    progress: Option<&Progress>,
) -> Vec<Mismatch> {
    if !full {
        return verify_sizes(dir, m, threads, progress, &|_| true);
    }
    let next = AtomicUsize::new(0);
    let found: Mutex<Vec<Mismatch>> = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..threads.clamp(1, 16) {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(e) = m.entries.get(i) else {
                    return;
                };
                let problem = check_entry(dir, e, true);
                if let Some(p) = progress.filter(|_| e.kind == EntryKind::File) {
                    p.add_bytes(e.size);
                }
                if let Some(reason) = problem {
                    found.lock().unwrap().push(Mismatch {
                        index: i,
                        path: e.path.clone(),
                        reason,
                    });
                }
            });
        }
    });
    let mut found = found.into_inner().unwrap_or_else(|p| p.into_inner());
    found.sort_by_key(|m| m.index);
    found
}

/// Kind and size of the entries that are `wanted`, by the listings of their
/// folders; what those do not confirm is asked for by itself. A cancel of
/// `progress` stops the look: the caller has to ask for it.
pub(crate) fn verify_sizes(
    dir: &Path,
    m: &Manifest,
    threads: usize,
    progress: Option<&Progress>,
    wanted: &(dyn Fn(&str) -> bool + Sync),
) -> Vec<Mismatch> {
    let (files, others): (Vec<_>, Vec<_>) = m
        .entries
        .iter()
        .enumerate()
        .filter(|(_, e)| wanted(&e.path))
        .partition(|(_, e)| e.kind == EntryKind::File);
    let sizes: Vec<_> = files.iter().map(|(_, e)| (e.path.as_str(), e.size)).collect();
    let left = unconfirmed(dir, &sizes, threads, progress);
    let mut found: Vec<Mismatch> = left
        .into_iter()
        .map(|at| files[at])
        .chain(others)
        .filter_map(|(index, e)| check_entry(dir, e, false).map(|reason| Mismatch { index, path: e.path.clone(), reason }))
        .collect();
    found.sort_by_key(|m| m.index);
    found
}

/// What is wrong with an entry, `None` when nothing is.
fn check_entry(dir: &Path, e: &Entry, full: bool) -> Option<String> {
    let path = local_path(dir, &e.path);
    match e.kind {
        EntryKind::Dir => match fs::symlink_metadata(&path) {
            Ok(md) if md.is_dir() => None,
            _ => Some("directory missing".to_string()),
        },
        EntryKind::Symlink => match fs::read_link(&path) {
            Ok(t) if t.to_str() == e.link_target.as_deref() => None,
            _ => Some("symlink missing or wrong".to_string()),
        },
        EntryKind::File => check_file(&path, e.size, e.sha256, full),
    }
}

fn check_file(path: &Path, size: u64, sha: Option<Hash>, full: bool) -> Option<String> {
    let md = match fs::symlink_metadata(path) {
        Ok(md) if md.is_file() => md,
        Ok(_) => return Some("not a regular file".into()),
        Err(_) => return Some("file missing".into()),
    };
    if md.len() != size {
        return Some(format!("size {} != {size}", md.len()));
    }
    if !full {
        return None;
    }
    let Ok(mut file) = fs::File::open(path) else {
        return Some("unreadable".into());
    };
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1024 * 1024];
    loop {
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => hasher.update(&buf[..n]),
            Err(_) => return Some("read error".into()),
        }
    }
    let digest: Hash = hasher.finalize().into();
    (Some(digest) != sha).then(|| "sha256 mismatch".into())
}
