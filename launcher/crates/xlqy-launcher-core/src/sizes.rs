//! Sizes of many files from the listings of their folders.
//!
//! Asking for each file by itself opens it, on Windows with the virus scanner
//! looking on, and on a cold hard disk it reads the record of every file. A
//! listing holds the names and sizes of a whole folder.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use crate::materialize::local_path;
use crate::progress::Progress;

/// Which of `wanted` (path with `/` below `root`, size) the listings do not
/// show as a file of that size, in order. A caller asks for these one by one:
/// a listing may be behind for a file with several names, and may spell a
/// name in another way. After a cancel of `progress` none are named.
pub(crate) fn unconfirmed(
    root: &Path,
    wanted: &[(&str, u64)],
    threads: usize,
    progress: Option<&Progress>,
) -> Vec<usize> {
    let mut folders: BTreeMap<&str, HashMap<&str, usize>> = BTreeMap::new();
    for (index, (path, _)) in wanted.iter().enumerate() {
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
        folders.entry(folder).or_default().insert(name, index);
    }
    let folders: Vec<_> = folders.into_iter().collect();
    let next = AtomicUsize::new(0);
    let seen = Mutex::new(vec![false; wanted.len()]);
    std::thread::scope(|scope| {
        for _ in 0..threads.clamp(1, 16) {
            scope.spawn(|| {
                while let Some((folder, names)) = folders.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let found = same_size(&local_path(root, folder), names, wanted);
                    if let Some(progress) = progress {
                        progress.add_bytes(names.values().map(|&index| wanted[index].1).sum());
                        if progress.cancelled() {
                            return;
                        }
                    }
                    let mut seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
                    found.into_iter().for_each(|index| seen[index] = true);
                }
            });
        }
    });
    if progress.is_some_and(Progress::cancelled) {
        return Vec::new();
    }
    let seen = seen.into_inner().unwrap_or_else(|poison| poison.into_inner());
    (0..wanted.len()).filter(|&index| !seen[index]).collect()
}

fn same_size(folder: &Path, names: &HashMap<&str, usize>, wanted: &[(&str, u64)]) -> Vec<usize> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let index = *names.get(entry.file_name().to_str()?)?;
            let data = entry.metadata().ok()?;
            (data.is_file() && data.len() == wanted[index].1).then_some(index)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_files_that_are_there_with_their_size_are_confirmed() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("a/folder")).unwrap();
        fs::write(dir.path().join("top"), b"123").unwrap();
        fs::write(dir.path().join("a/same"), b"1234").unwrap();
        fs::write(dir.path().join("a/short"), b"1").unwrap();
        let wanted = [("top", 3), ("a/same", 4), ("a/short", 4), ("a/none", 4), ("a/folder", 0), ("gone/x", 1)];

        // Act
        let left = unconfirmed(dir.path(), &wanted, 4, None);

        // Assert
        assert_eq!(left, [2, 3, 4, 5]);
    }
}
