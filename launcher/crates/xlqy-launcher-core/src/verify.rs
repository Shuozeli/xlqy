//! Tree verification (design §4.7): quick (kind + size, before every
//! launch) or full (SHA-256 of every file, for staging and "验证并修复").

use std::fs;
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use sha2::{Digest, Sha256};
use xlqy_dist_core::model::{EntryKind, Manifest};
use xlqy_dist_core::Hash;

use crate::materialize::local_path;
use crate::progress::Progress;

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
    let next = AtomicUsize::new(0);
    let found: Mutex<Vec<Mismatch>> = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..threads.clamp(1, 16) {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(e) = m.entries.get(i) else {
                    return;
                };
                let path = local_path(dir, &e.path);
                let problem = match e.kind {
                    EntryKind::Dir => match fs::symlink_metadata(&path) {
                        Ok(md) if md.is_dir() => None,
                        _ => Some("directory missing".to_string()),
                    },
                    EntryKind::Symlink => match fs::read_link(&path) {
                        Ok(t) if t.to_str() == e.link_target.as_deref() => None,
                        _ => Some("symlink missing or wrong".to_string()),
                    },
                    EntryKind::File => {
                        let problem = check_file(&path, e.size, e.sha256, full);
                        if let Some(p) = progress {
                            p.add_bytes(e.size);
                        }
                        problem
                    }
                };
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
