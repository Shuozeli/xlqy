//! One exclusive, non-blocking OS lock on a file, held until dropped. The OS
//! frees it when the process ends, also after a crash.
//!
//! macOS: `flock(LOCK_EX | LOCK_NB)`, what Electron's `O_EXLOCK` takes.
//! Windows: the file is opened without sharing, what Electron's
//! `UV_FS_O_EXLOCK` does. So the Electron client, the launcher and this
//! client exclude each other.

use std::fs::{File, OpenOptions};
use std::path::Path;

#[derive(Debug)]
pub struct FileLock {
    file: File,
}

impl Drop for FileLock {
    /// Unlocks by hand: a child process that is just being started can hold a
    /// copy of the file for a moment, and closing ours would not free the lock.
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}

pub fn try_lock(path: &Path) -> Option<FileLock> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).ok()?;
    }
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, 0);
    let file = options.open(path).ok()?;
    file.try_lock().ok()?;
    Some(FileLock { file })
}
