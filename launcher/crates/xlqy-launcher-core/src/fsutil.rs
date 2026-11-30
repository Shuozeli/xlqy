//! File-system helpers: file reuse (APFS `clonefile` -> hard link -> copy),
//! read-only modes, durable atomic writes, robust tree removal, free space.

use std::fs;
use std::io::Write;
use std::path::Path;

use anyhow::{Context, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReuseMethod {
    Clone,
    HardLink,
    Copy,
}

/// Make `dst` (which must not exist) have `src`'s bytes, as cheaply as the
/// file system allows. Hard links are only used when `allow_link` is true
/// (the caller guarantees the mode is identical, since links share it).
pub fn reuse_file(src: &Path, dst: &Path, allow_link: bool) -> Result<ReuseMethod> {
    #[cfg(target_os = "macos")]
    if clonefile(src, dst).is_ok() {
        return Ok(ReuseMethod::Clone);
    }
    if allow_link && fs::hard_link(src, dst).is_ok() {
        return Ok(ReuseMethod::HardLink);
    }
    fs::copy(src, dst).with_context(|| format!("copy {} -> {}", src.display(), dst.display()))?;
    Ok(ReuseMethod::Copy)
}

#[cfg(target_os = "macos")]
fn clonefile(src: &Path, dst: &Path) -> std::io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let src = CString::new(src.as_os_str().as_bytes())?;
    let dst = CString::new(dst.as_os_str().as_bytes())?;
    // CLONE_NOFOLLOW = 1: never follow a symlink at `src`.
    let rc = unsafe { libc::clonefile(src.as_ptr(), dst.as_ptr(), 1) };
    if rc == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

/// Installed files are read-only (design §4.5) so a game cannot write into
/// an inode shared with another version. Executable bits come from `mode`.
pub fn set_installed_mode(path: &Path, mode: u16) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let bits = u32::from(mode) & 0o555 | 0o444;
        fs::set_permissions(path, fs::Permissions::from_mode(bits))?;
    }
    #[cfg(not(unix))]
    {
        let _ = mode;
        let mut perms = fs::metadata(path)?.permissions();
        perms.set_readonly(true);
        fs::set_permissions(path, perms)?;
    }
    Ok(())
}

/// Waits between attempts of a file operation that hit a transient lock:
/// about 26 s in all, long enough for an anti-virus scan of a freshly
/// written file or tree (Windows Defender, 360, Huorong) to let go.
pub const LOCK_RETRY_MS: &[u64] = &[50, 100, 200, 400, 800, 1600, 3200, 5000, 5000, 5000, 5000];

/// An error that usually means another process (anti-virus, the search
/// indexer, a backup tool) has the file open for a moment: Windows
/// `ERROR_ACCESS_DENIED` (5), `ERROR_SHARING_VIOLATION` (32),
/// `ERROR_LOCK_VIOLATION` (33) and `ERROR_DIR_NOT_EMPTY` (145, a deleted
/// file still open elsewhere), or a busy resource anywhere.
pub fn is_transient_lock(e: &std::io::Error) -> bool {
    if e.kind() == std::io::ErrorKind::ResourceBusy {
        return true;
    }
    cfg!(windows) && matches!(e.raw_os_error(), Some(5 | 32 | 33 | 145))
}

/// Run `op`, retrying it after [`LOCK_RETRY_MS`] while it fails with a
/// [`is_transient_lock`] error. Other errors (and the last one) are
/// returned as they are.
pub fn retry_transient<T>(op: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    let delays: Vec<std::time::Duration> =
        LOCK_RETRY_MS.iter().map(|ms| std::time::Duration::from_millis(*ms)).collect();
    retry_transient_with(&delays, op)
}

/// [`retry_transient`] with explicit waits (tests).
pub fn retry_transient_with<T>(
    delays: &[std::time::Duration],
    mut op: impl FnMut() -> std::io::Result<T>,
) -> std::io::Result<T> {
    let mut waits = delays.iter();
    loop {
        match op() {
            Err(e) if is_transient_lock(&e) => match waits.next() {
                Some(d) => {
                    crate::logfile::write(&format!("file busy, retrying in {} ms: {e}", d.as_millis()));
                    std::thread::sleep(*d);
                }
                None => return Err(e),
            },
            other => return other,
        }
    }
}

/// `fs::rename`, waiting out a transient lock on either side.
pub fn rename_retry(from: &Path, to: &Path) -> std::io::Result<()> {
    retry_transient(|| fs::rename(from, to))
}

/// Write via a temporary sibling, fsync, rename, then fsync the directory:
/// after return the new content survives power loss.
pub fn write_durable(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path.parent().context("path has no parent")?;
    fs::create_dir_all(parent)?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let tmp = parent.join(format!(".{name}.tmp-{}", std::process::id()));
    {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    rename_retry(&tmp, path).with_context(|| format!("rename into {}", path.display()))?;
    sync_dir(parent);
    Ok(())
}

/// fsync a directory so a rename inside it is durable (no-op on Windows).
pub fn sync_dir(dir: &Path) {
    #[cfg(unix)]
    if let Ok(d) = fs::File::open(dir) {
        let _ = d.sync_all();
    }
    let _ = dir;
}

/// Remove a tree, clearing read-only attributes if the first attempt fails.
pub fn remove_tree(path: &Path) -> Result<()> {
    if fs::symlink_metadata(path).is_err() {
        return Ok(());
    }
    if fs::remove_dir_all(path).is_ok() {
        return Ok(());
    }
    retry_transient(|| {
        make_writable(path);
        match fs::remove_dir_all(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            other => other,
        }
    })
    .with_context(|| format!("remove {}", path.display()))
}

fn make_writable(path: &Path) {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return;
    };
    if meta.file_type().is_symlink() {
        return;
    }
    let mut perms = meta.permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    perms.set_readonly(false);
    let _ = fs::set_permissions(path, perms);
    if meta.is_dir() {
        if let Ok(entries) = fs::read_dir(path) {
            for entry in entries.flatten() {
                make_writable(&entry.path());
            }
        }
    }
}

/// Remove one file even if it is read-only.
pub fn remove_file(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => retry_transient(|| {
            make_writable(path);
            match fs::remove_file(path) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                other => other,
            }
        })
        .with_context(|| format!("remove {}", path.display())),
    }
}

/// Bytes available to this user on the volume holding `path`.
pub fn free_space(path: &Path) -> Option<u64> {
    let mut probe = path.to_path_buf();
    while !probe.exists() {
        probe = probe.parent()?.to_path_buf();
    }
    free_space_at(&probe)
}

#[cfg(unix)]
fn free_space_at(path: &Path) -> Option<u64> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let c = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut stat) } != 0 {
        return None;
    }
    #[allow(clippy::unnecessary_cast)]
    Some(stat.f_bavail as u64 * stat.f_frsize as u64)
}

#[cfg(windows)]
fn free_space_at(path: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut available = 0u64;
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut available,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some(available)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reused_file_has_identical_bytes() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src");
        fs::write(&src, b"same bytes").unwrap();
        let dst = dir.path().join("dst");

        // Act
        let method = reuse_file(&src, &dst, true).unwrap();

        // Assert
        assert_eq!(fs::read(&dst).unwrap(), b"same bytes");
        if cfg!(target_os = "macos") {
            assert_eq!(method, ReuseMethod::Clone);
        }
    }

    #[test]
    fn read_only_tree_can_be_removed() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let tree = dir.path().join("tree/sub");
        fs::create_dir_all(&tree).unwrap();
        let file = tree.join("f");
        fs::write(&file, b"x").unwrap();
        set_installed_mode(&file, 0o644).unwrap();

        // Act
        remove_tree(&dir.path().join("tree")).unwrap();

        // Assert
        assert!(!dir.path().join("tree").exists());
    }

    #[test]
    fn a_briefly_locked_file_operation_is_retried_until_it_succeeds() {
        // Arrange: busy twice (a scanner holding the file), then free.
        let mut calls = 0;
        let delays = [std::time::Duration::from_millis(1); 5];

        // Act
        let result = retry_transient_with(&delays, || {
            calls += 1;
            if calls <= 2 {
                Err(std::io::Error::from(std::io::ErrorKind::ResourceBusy))
            } else {
                Ok(calls)
            }
        });

        // Assert
        assert_eq!(result.unwrap(), 3);
    }

    #[test]
    fn a_lasting_lock_gives_up_after_the_last_wait() {
        // Arrange
        let mut calls = 0;
        let delays = [std::time::Duration::from_millis(1); 3];

        // Act
        let result: std::io::Result<()> = retry_transient_with(&delays, || {
            calls += 1;
            Err(std::io::Error::from(std::io::ErrorKind::ResourceBusy))
        });

        // Assert
        assert_eq!(result.unwrap_err().kind(), std::io::ErrorKind::ResourceBusy);
        assert_eq!(calls, 4);
    }

    #[test]
    fn other_errors_are_not_retried() {
        // Arrange
        let mut calls = 0;
        let delays = [std::time::Duration::from_millis(1); 3];

        // Act
        let result: std::io::Result<()> = retry_transient_with(&delays, || {
            calls += 1;
            Err(std::io::Error::from(std::io::ErrorKind::NotFound))
        });

        // Assert
        assert_eq!(result.unwrap_err().kind(), std::io::ErrorKind::NotFound);
        assert_eq!(calls, 1);
    }

    #[test]
    fn windows_sharing_violations_count_as_transient_locks() {
        // Arrange
        let sharing = std::io::Error::from_raw_os_error(32);
        let busy = std::io::Error::from(std::io::ErrorKind::ResourceBusy);

        // Act
        let (sharing, busy) = (is_transient_lock(&sharing), is_transient_lock(&busy));

        // Assert: raw 32 is EPIPE elsewhere, so only Windows retries it.
        assert_eq!(sharing, cfg!(windows));
        assert!(busy);
    }

    #[cfg(windows)]
    #[test]
    fn a_rename_waits_until_another_process_lets_go_of_the_file() {
        // Arrange: another handle without FILE_SHARE_DELETE (what a scanner
        // holds) blocks the rename until it is closed 400 ms later.
        use std::os::windows::fs::OpenOptionsExt;
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("b.part"), dir.path().join("b.xblob"));
        fs::write(&from, b"blob").unwrap();
        let held = fs::OpenOptions::new().read(true).share_mode(0).open(&from).unwrap();
        let blocked = fs::rename(&from, &to).unwrap_err();
        let release = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(400));
            drop(held);
        });

        // Act
        let result = rename_retry(&from, &to);

        // Assert
        release.join().unwrap();
        assert!(is_transient_lock(&blocked), "{blocked:?}");
        result.unwrap();
        assert_eq!(fs::read(&to).unwrap(), b"blob");
    }

    #[test]
    fn durable_write_replaces_content() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state/installed.xst");
        write_durable(&path, b"old").unwrap();

        // Act
        write_durable(&path, b"new").unwrap();

        // Assert
        assert_eq!(fs::read(&path).unwrap(), b"new");
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn free_space_is_reported_for_missing_subdirectory() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();

        // Act
        let free = free_space(&dir.path().join("not/yet/created"));

        // Assert
        assert!(free.unwrap_or(0) > 0);
    }
}
