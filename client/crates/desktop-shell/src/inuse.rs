//! Marks the launcher's `versions/<n>` as in use while the game runs
//! (desktop/electron/inuse.js): a lock on `.inuse-<slot>`, and on the legacy
//! `.inuse` when no other window holds it. Locks not taken yet are retried.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::Duration;

use crate::lock::{try_lock, FileLock};

const RETRY: Duration = Duration::from_secs(2);

/// Held for the whole life of the game; dropping it frees the version.
pub struct InUse {
    stop: Option<Sender<()>>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl InUse {
    /// `file` is `XLQY_INUSE_FILE`; `None` when the launcher did not start us.
    pub fn hold(file: Option<PathBuf>, slot: usize, log: impl Fn(&str) + Send + 'static) -> Self {
        let Some(file) = file else {
            return Self {
                stop: None,
                worker: None,
            };
        };
        let mut wanted: Vec<(PathBuf, Option<FileLock>)> = [slot_file(&file, slot), file]
            .map(|path| (path, None))
            .into();
        take(&mut wanted, &log);
        let (stop, stopped) = mpsc::channel::<()>();
        let worker = std::thread::Builder::new()
            .name("xlqy-in-use".into())
            .spawn(move || {
                while matches!(stopped.recv_timeout(RETRY), Err(RecvTimeoutError::Timeout)) {
                    take(&mut wanted, &log);
                }
            })
            .ok();
        Self {
            stop: Some(stop),
            worker,
        }
    }
}

impl Drop for InUse {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn slot_file(file: &Path, slot: usize) -> PathBuf {
    file.with_file_name(format!(".inuse-{slot}"))
}

fn take(wanted: &mut [(PathBuf, Option<FileLock>)], log: &dyn Fn(&str)) {
    for (path, held) in wanted.iter_mut().filter(|(_, held)| held.is_none()) {
        *held = try_lock(path);
        if held.is_some() {
            log(&format!("holding in-use lock {}", path.display()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::tests::TemporaryDirectory;

    #[test]
    fn the_version_stays_in_use_until_the_last_window_closes() {
        // Arrange
        let version = TemporaryDirectory::new("inuse");
        let legacy = version.path().join(".inuse");
        let first = InUse::hold(Some(legacy.clone()), 0, |_| {});
        let second = InUse::hold(Some(legacy.clone()), 1, |_| {});

        // Act
        drop(first);
        let second_slot_free = try_lock(&version.path().join(".inuse-1")).is_some();
        drop(second);
        let all_free = [".inuse", ".inuse-0", ".inuse-1"]
            .iter()
            .all(|name| try_lock(&version.path().join(name)).is_some());

        // Assert
        assert!(!second_slot_free);
        assert!(all_free);
    }

    #[test]
    fn without_a_launcher_nothing_is_locked() {
        // Arrange
        let none = None;

        // Act
        let held = InUse::hold(none, 0, |_| panic!("nothing to hold"));

        // Assert
        assert!(held.worker.is_none());
    }
}
