//! Game-running detection (design §4.7) and the one-launcher-per-root lock.
//!
//! A version is in use when either
//! * someone holds `versions/<n>/.inuse` or `versions/<n>/.inuse-<slot>`:
//!   the game itself (Electron `inuse.js` opens them with `O_EXLOCK` =
//!   `flock` on macOS, share mode 0 on Windows; the launcher passes the
//!   `.inuse` path in `XLQY_INUSE_FILE`) or a waiting launcher
//!   (`File::try_lock`). Several game windows (多开) each hold their own
//!   `.inuse-<slot>`, so the version stays in use until the last one exits;
//!   one of them also holds the legacy `.inuse` that launchers before 多开
//!   check (taken over within seconds when its holder exits); or
//! * `state/running` names a live process we launched for that version
//!   *less than [`STARTUP_GRACE_SECS`] ago* — only the window before the
//!   game has taken its lock, so a recycled pid cannot keep a version busy.
//!
//! In-use versions are never deleted or repaired; updates still install
//! into a new directory and flip `current`, effective on the next launch.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result};

use crate::error::{fail, Kind};
use crate::layout::Layout;

/// Exclusive lock on `state/launcher.lock`, released on drop.
pub struct LauncherLock {
    _file: fs::File,
}

impl LauncherLock {
    pub fn acquire(layout: &Layout) -> Result<Self> {
        fs::create_dir_all(layout.state_dir()).map_err(|e| {
            fail(
                Kind::Permission,
                format!("create {}: {e}", layout.state_dir().display()),
            )
        })?;
        let file = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(layout.lock_file())?;
        match file.try_lock() {
            Ok(()) => Ok(Self { _file: file }),
            Err(fs::TryLockError::WouldBlock) => Err(fail(
                Kind::Busy,
                format!("{} is locked by another launcher", layout.root.display()),
            )),
            Err(fs::TryLockError::Error(e)) => Err(e).context("lock launcher.lock"),
        }
    }
}

/// Holds `.inuse` for a version while a game launched by us runs.
pub struct InUseGuard {
    _file: Option<fs::File>,
}

/// Take `.inuse` without blocking. When a running game window already holds
/// it the version is in use anyway, so the guard then holds nothing (a
/// blocking lock would wait for that other window to exit).
pub fn hold_in_use(version_dir: &Path) -> Result<InUseGuard> {
    let file = match fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(inuse_path(version_dir))
    {
        Ok(file) => file,
        Err(e) if cfg!(windows) && e.raw_os_error() == Some(32) => return Ok(InUseGuard { _file: None }),
        Err(e) => return Err(e.into()),
    };
    match file.try_lock() {
        Ok(()) => Ok(InUseGuard { _file: Some(file) }),
        Err(fs::TryLockError::WouldBlock) => Ok(InUseGuard { _file: None }),
        Err(fs::TryLockError::Error(e)) => Err(e).context("lock .inuse"),
    }
}

/// Seconds after a launch during which the recorded pid counts as running.
pub const STARTUP_GRACE_SECS: u64 = 60;
/// Environment variable naming the `.inuse` file the game must hold.
pub const INUSE_ENV: &str = "XLQY_INUSE_FILE";

pub fn inuse_path(version_dir: &Path) -> std::path::PathBuf {
    version_dir.join(".inuse")
}

/// Highest number of game windows (Electron `instance.js` MAX_INSTANCES).
pub const MAX_GAME_WINDOWS: usize = 8;

/// `versions/<n>/.inuse-<slot>`: held by game window `slot` (多开).
pub fn slot_inuse_path(version_dir: &Path, slot: usize) -> std::path::PathBuf {
    version_dir.join(format!(".inuse-{slot}"))
}

/// What the game windows left in their in-use files: a window writes a word
/// there when it opens, another when it could not read a picture pack, and
/// nothing when it ends properly (Electron `inuse.js`). `keep` gets the first
/// such note before all are cleared. Only for when no window runs.
pub fn take_game_notes(version_dir: &Path, keep: impl FnOnce(&str)) -> Option<String> {
    let files = || (0..MAX_GAME_WINDOWS).map(|slot| slot_inuse_path(version_dir, slot));
    let note = files().find_map(|file| {
        let text = fs::read_to_string(file).ok()?;
        text.split_whitespace().next().map(str::to_owned)
    })?;
    keep(&note);
    for file in files() {
        // `create` stays off: a window that never ran has no file.
        let _ = fs::OpenOptions::new().write(true).truncate(true).open(file);
    }
    Some(note)
}

fn file_locked(path: &Path) -> bool {
    let file = match fs::OpenOptions::new().write(true).open(path) {
        Ok(f) => f,
        // Windows: the game opened it with share mode 0 (ERROR_SHARING_VIOLATION).
        Err(e) if cfg!(windows) && e.raw_os_error() == Some(32) => return true,
        Err(_) => return false,
    };
    matches!(file.try_lock(), Err(fs::TryLockError::WouldBlock))
}

/// Any game window (or a waiting launcher) holds one of the version's
/// in-use files.
fn inuse_locked(version_dir: &Path) -> bool {
    file_locked(&inuse_path(version_dir))
        || (0..MAX_GAME_WINDOWS).any(|slot| file_locked(&slot_inuse_path(version_dir, slot)))
}

/// `state/running`: `<pid> <build_seq> <launched unix>`.
pub fn record_launch(layout: &Layout, pid: u32, build_seq: u64) -> Result<()> {
    let line = format!("{pid} {build_seq} {}\n", crate::now_unix());
    crate::fsutil::write_durable(&layout.running_file(), line.as_bytes())
}

pub fn clear_launch(layout: &Layout) {
    let _ = fs::remove_file(layout.running_file());
}

fn recorded(layout: &Layout) -> Option<(u32, u64, u64)> {
    let text = fs::read_to_string(layout.running_file()).ok()?;
    let mut parts = text.split_whitespace();
    let pid = parts.next()?.parse().ok()?;
    let seq = parts.next()?.parse().ok()?;
    let at = parts.next().and_then(|t| t.parse().ok()).unwrap_or(0);
    Some((pid, seq, at))
}

/// Build sequences of versions currently in use.
pub fn running_versions(layout: &Layout) -> Vec<u64> {
    let mut seqs = Vec::new();
    if let Ok(entries) = fs::read_dir(layout.versions()) {
        for entry in entries.flatten() {
            let seq = entry.file_name().to_str().and_then(|n| n.parse::<u64>().ok());
            if let Some(seq) = seq {
                if inuse_locked(&entry.path()) {
                    seqs.push(seq);
                }
            }
        }
    }
    match recorded(layout) {
        Some((pid, seq, at))
            if crate::now_unix().saturating_sub(at) <= STARTUP_GRACE_SECS && pid_alive(pid) =>
        {
            seqs.push(seq)
        }
        Some(_) => clear_launch(layout),
        None => {}
    }
    seqs.sort_unstable();
    seqs.dedup();
    seqs
}

pub fn is_in_use(layout: &Layout, build_seq: u64) -> bool {
    running_versions(layout).contains(&build_seq)
}

/// Fail with [`Kind::GameRunning`] while any game window runs from `layout`.
/// Install, update, repair, uninstall and self-update call this; starting
/// another window does not (多开).
pub fn ensure_no_game_running(layout: &Layout, what: &str) -> Result<()> {
    if running_versions(layout).is_empty() {
        Ok(())
    } else {
        Err(fail(Kind::GameRunning, format!("cannot {what} while the game is running")))
    }
}

/// Fail while a game runs from this user's install: the saved install
/// directory (when settings exist) and the default game root.
pub fn ensure_no_game_running_for(paths: &crate::paths::InstallPaths, what: &str) -> Result<()> {
    let mut roots = vec![paths.game_root()];
    if paths.settings_file().exists() {
        if let Ok(s) = crate::settings::load(&paths.settings_file()) {
            roots.push(s.install_dir);
        }
    }
    for root in roots {
        if root.exists() {
            ensure_no_game_running(&Layout::new(root), what)?;
        }
    }
    Ok(())
}

#[cfg(unix)]
pub fn pid_alive(pid: u32) -> bool {
    let Ok(pid) = i32::try_from(pid) else {
        return false;
    };
    if pid <= 0 {
        return false;
    }
    let rc = unsafe { libc::kill(pid, 0) };
    rc == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

#[cfg(windows)]
pub fn pid_alive(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return false;
        }
        let mut code = 0u32;
        let ok = GetExitCodeProcess(handle, &mut code);
        CloseHandle(handle);
        ok != 0 && code == STILL_ACTIVE as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn second_launcher_on_same_root_is_busy() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let _first = LauncherLock::acquire(&layout).unwrap();

        // Act
        let second = LauncherLock::acquire(&layout);

        // Assert
        let err = second.err().expect("second lock must fail");
        assert_eq!(crate::error::kind_of(&err), Kind::Busy);
    }

    #[test]
    fn held_inuse_lock_marks_version_running() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        fs::create_dir_all(layout.version_dir(3)).unwrap();
        let guard = hold_in_use(&layout.version_dir(3)).unwrap();

        // Act
        let running = running_versions(&layout);
        drop(guard);
        let after = running_versions(&layout);

        // Assert
        assert_eq!(running, vec![3]);
        assert!(after.is_empty());
    }

    #[test]
    fn any_held_window_inuse_file_marks_version_running() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let version = layout.version_dir(6);
        fs::create_dir_all(&version).unwrap();
        let window = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(slot_inuse_path(&version, 5))
            .unwrap();
        window.lock().unwrap();

        // Act
        let running = running_versions(&layout);
        drop(window);
        let after = running_versions(&layout);

        // Assert
        assert_eq!(running, vec![6]);
        assert!(after.is_empty());
    }

    #[test]
    fn waiting_launcher_does_not_block_on_a_window_holding_inuse() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let version = dir.path().join("7");
        fs::create_dir_all(&version).unwrap();
        let window = hold_in_use(&version).unwrap();

        // Act
        let second = hold_in_use(&version);

        // Assert
        assert!(second.is_ok());
        drop(window);
    }

    #[test]
    fn ensure_no_game_running_refuses_while_a_window_runs() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        fs::create_dir_all(layout.version_dir(2)).unwrap();
        let guard = hold_in_use(&layout.version_dir(2)).unwrap();

        // Act
        let refused = ensure_no_game_running(&layout, "update");

        // Assert
        assert_eq!(crate::error::kind_of(&refused.unwrap_err()), Kind::GameRunning);
        drop(guard);
    }

    #[test]
    fn live_pid_outside_startup_grace_is_not_running() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let line = format!("{} 4 {}\n", std::process::id(), crate::now_unix() - STARTUP_GRACE_SECS - 5);
        crate::fsutil::write_durable(&layout.running_file(), line.as_bytes()).unwrap();

        // Act
        let running = running_versions(&layout);

        // Assert
        assert!(running.is_empty());
    }

    #[test]
    fn live_pid_inside_startup_grace_is_running() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        record_launch(&layout, std::process::id(), 4).unwrap();

        // Act
        let running = running_versions(&layout);

        // Assert
        assert_eq!(running, vec![4]);
    }

    #[test]
    fn dead_recorded_pid_is_cleared() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        record_launch(&layout, 0x7fff_fff0, 5).unwrap();

        // Act
        let running = running_versions(&layout);

        // Assert
        assert!(running.is_empty());
        assert!(!layout.running_file().exists());
    }
}
