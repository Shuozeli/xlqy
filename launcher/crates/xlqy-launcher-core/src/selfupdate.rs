//! Launcher self-update (design §5.1). The launcher is the channel's
//! `Product::Launcher` entry and goes through the same signed manifest /
//! blob / install transaction as the game, into its own root
//! (`<data>/launcher`, see [`crate::paths`]). That root's `current` is the
//! *staged* build; [`apply`] then puts it at the installed location:
//!
//! * macOS: clone the bundle to `.XLQY Launcher.app.new` next to the
//!   installed one, `renamex_np(RENAME_SWAP)` (atomic APFS directory swap;
//!   the running process keeps its old inodes), delete the swapped-out copy.
//! * Windows: a running exe cannot be overwritten but can be renamed:
//!   `XLQY Launcher.exe` -> `XLQY Launcher.old.exe`, the new file moves in;
//!   the relaunched process (`--post-update`) deletes `.old.exe`.
//!
//! Rollback protection, in addition to the channel/keyset `seq` checks of
//! the shared trust state: a staged build older than the running one is
//! never applied unless its channel entry carries `allow_downgrade`, and
//! the staged tree is fully re-hashed against its signed manifest first.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};
use xlqy_dist_core::model::Product;

use crate::error::{fail, Kind};
use crate::fsutil::{remove_file, remove_tree};
use crate::layout::Layout;
use crate::ops::{self, Config};
use crate::paths::{InstallPaths, LAUNCHER_APP};
use crate::progress::Progress;
use crate::repair::current;
use crate::transport::Transport;
use crate::verify::verify_tree;

/// A launcher build committed in the launcher root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Staged {
    pub build_seq: u64,
    pub version: String,
    /// `<launcher root>/versions/<n>`; holds [`LAUNCHER_APP`].
    pub dir: PathBuf,
    /// The channel entry that offered it allows a downgrade.
    pub allow_downgrade: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Applied {
    /// The installed launcher already is the staged build.
    UpToDate(u64),
    Swapped { from: u64, to: u64 },
}

/// `Config` for the launcher's own root (same channel and mirrors as the game).
pub fn launcher_config(paths: &InstallPaths, game: &Config) -> Config {
    Config {
        root: paths.launcher_root(),
        product: Product::Launcher,
        ..clone_config(game)
    }
}

fn clone_config(c: &Config) -> Config {
    c.clone()
}

/// The build committed in the launcher root, if any.
pub fn staged(paths: &InstallPaths) -> Result<Option<Staged>> {
    let layout = Layout::new(paths.launcher_root());
    match current(&layout) {
        Ok((cur, _)) => Ok(Some(Staged {
            build_seq: cur.build_seq,
            version: cur.version,
            dir: layout.version_dir(cur.build_seq),
            allow_downgrade: false,
        })),
        Err(e) if crate::error::kind_of(&e) == Kind::NotInstalled => Ok(None),
        Err(e) => Err(e),
    }
}

/// Download + verify + commit the channel's launcher build into the
/// launcher root (`cfg` from [`launcher_config`]). Never touches the
/// installed launcher.
pub fn stage(cfg: &Config, transport: &dyn Transport, progress: &Progress) -> Result<Staged> {
    let (release, _report) = ops::update(cfg, transport, progress)?;
    let paths_root = Layout::new(&cfg.root);
    Ok(Staged {
        build_seq: release.manifest.build_seq,
        version: release.manifest.version.clone(),
        dir: paths_root.version_dir(release.manifest.build_seq),
        allow_downgrade: release.entry.allow_downgrade,
    })
}

/// Put `staged` at the installed location if it is newer than `running`
/// (the build sequence compiled into this process).
pub fn apply(paths: &InstallPaths, staged: &Staged, running: u64) -> Result<Applied> {
    let installed = paths.installed_launcher();
    if staged.build_seq == running && installed.exists() {
        return Ok(Applied::UpToDate(running));
    }
    if staged.build_seq < running && !staged.allow_downgrade {
        return Err(fail(
            Kind::Downgrade,
            format!("staged launcher {} is older than running {running}", staged.build_seq),
        ));
    }
    // Like every install step: never while a game window runs (多开).
    crate::running::ensure_no_game_running_for(paths, "update the launcher")?;
    verify_staged(paths)?;
    place(paths, staged)?;
    Layout::new(paths.launcher_root()).log(&format!(
        "self-update: installed launcher {} (was {running}) at {}",
        staged.build_seq,
        installed.display()
    ));
    Ok(Applied::Swapped {
        from: running,
        to: staged.build_seq,
    })
}

/// Full SHA-256 check of the committed launcher tree.
fn verify_staged(paths: &InstallPaths) -> Result<()> {
    let layout = Layout::new(paths.launcher_root());
    let (cur, m) = current(&layout)?;
    let bad = verify_tree(&layout.version_dir(cur.build_seq), &m, true, 4, None);
    match bad.first() {
        Some(b) => Err(fail(Kind::Integrity, format!("staged launcher {}: {}", b.path, b.reason))),
        None => Ok(()),
    }
}

/// The program `exe` as it can be installed: on macOS the bundle around it.
pub fn own_program(exe: &Path) -> Option<PathBuf> {
    if cfg!(windows) {
        return Some(exe.to_path_buf());
    }
    exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app")).map(Path::to_path_buf)
}

/// This program as a build to install.
pub fn own_build(program: &Path) -> Staged {
    Staged {
        build_seq: crate::roots::LAUNCHER_BUILD_SEQ,
        version: env!("CARGO_PKG_VERSION").to_owned(),
        dir: program.parent().unwrap_or(program).to_path_buf(),
        allow_downgrade: false,
    }
}

/// Install `program` ([`own_program`]) as it is. A mark of a download goes
/// along with it: whether to ask the player about such a file is up to the
/// system, so nothing here may take the mark away.
pub fn place_own(paths: &InstallPaths, program: &Path) -> Result<()> {
    crate::running::ensure_no_game_running_for(paths, "update the launcher")?;
    fs::create_dir_all(&paths.app_dir)
        .map_err(|e| fail(Kind::Permission, format!("create {}: {e}", paths.app_dir.display())))?;
    let installed = paths.installed_launcher();
    platform_place(program, &installed)?;
    Layout::new(paths.launcher_root()).log(&format!("setup: installed this program at {}", installed.display()));
    Ok(())
}

/// Install the staged tree at [`InstallPaths::installed_launcher`].
pub fn place(paths: &InstallPaths, staged: &Staged) -> Result<()> {
    let src = staged.dir.join(LAUNCHER_APP);
    if !src.exists() {
        return Err(fail(
            Kind::Integrity,
            format!("launcher build {} has no {LAUNCHER_APP}", staged.build_seq),
        ));
    }
    fs::create_dir_all(&paths.app_dir)
        .map_err(|e| fail(Kind::Permission, format!("create {}: {e}", paths.app_dir.display())))?;
    platform_place(&src, &paths.installed_launcher())
}

#[cfg(not(windows))]
fn platform_place(src: &Path, dst: &Path) -> Result<()> {
    let tmp = sibling(dst, ".", ".new");
    remove_tree(&tmp)?;
    copy_tree(src, &tmp)?;
    if fs::symlink_metadata(dst).is_ok() {
        swap(&tmp, dst)?;
        remove_tree(&tmp)?; // now the old bundle
    } else {
        fs::rename(&tmp, dst).with_context(|| format!("move into {}", dst.display()))?;
    }
    crate::fsutil::sync_dir(dst.parent().unwrap_or(Path::new(".")));
    Ok(())
}

#[cfg(target_os = "macos")]
fn swap(a: &Path, b: &Path) -> Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let ca = CString::new(a.as_os_str().as_bytes())?;
    let cb = CString::new(b.as_os_str().as_bytes())?;
    let rc = unsafe { libc::renamex_np(ca.as_ptr(), cb.as_ptr(), libc::RENAME_SWAP) };
    if rc != 0 {
        let e = std::io::Error::last_os_error();
        return Err(fail(Kind::Permission, format!("swap {}: {e}", b.display())));
    }
    Ok(())
}

#[cfg(all(unix, not(target_os = "macos")))]
fn swap(a: &Path, b: &Path) -> Result<()> {
    // Not a shipped platform; keep a correct, non-atomic fallback for tests.
    let old = sibling(b, ".", ".swap");
    fs::rename(b, &old)?;
    fs::rename(a, b)?;
    fs::rename(&old, a)?;
    Ok(())
}

#[cfg(windows)]
fn platform_place(src: &Path, dst: &Path) -> Result<()> {
    let new = with_suffix(dst, ".new.exe");
    let old = with_suffix(dst, ".old.exe");
    remove_file(&new)?;
    fs::copy(src, &new).with_context(|| format!("copy to {}", new.display()))?;
    let mut perms = fs::metadata(&new)?.permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    perms.set_readonly(false);
    fs::set_permissions(&new, perms)?;
    remove_file(&old).map_err(|e| {
        fail(Kind::Busy, format!("previous launcher still running ({}): {e:#}", old.display()))
    })?;
    let had_old = dst.exists();
    if had_old {
        fs::rename(dst, &old).map_err(|e| fail(Kind::Permission, format!("rename running exe: {e}")))?;
    }
    if let Err(e) = fs::rename(&new, dst) {
        if had_old {
            let _ = fs::rename(&old, dst);
        }
        return Err(fail(Kind::Permission, format!("move new launcher in: {e}")));
    }
    Ok(())
}

/// `XLQY Launcher.exe` -> `XLQY Launcher<suffix>`.
pub fn with_suffix(exe: &Path, suffix: &str) -> PathBuf {
    let stem = exe.file_stem().and_then(|s| s.to_str()).unwrap_or("launcher");
    exe.with_file_name(format!("{stem}{suffix}"))
}

#[cfg(not(windows))]
fn sibling(path: &Path, prefix: &str, suffix: &str) -> PathBuf {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("app");
    path.with_file_name(format!("{prefix}{name}{suffix}"))
}

/// Recursive copy keeping modes and symlinks (APFS: one directory clone).
#[cfg(not(windows))]
fn copy_tree(src: &Path, dst: &Path) -> Result<()> {
    #[cfg(target_os = "macos")]
    if crate::fsutil::reuse_file(src, dst, false).is_ok_and(|m| m == crate::fsutil::ReuseMethod::Clone)
    {
        return Ok(());
    }
    let meta = fs::symlink_metadata(src)?;
    if meta.file_type().is_symlink() {
        std::os::unix::fs::symlink(fs::read_link(src)?, dst)?;
    } else if meta.is_dir() {
        fs::create_dir(dst)?;
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            copy_tree(&entry.path(), &dst.join(entry.file_name()))?;
        }
        fs::set_permissions(dst, meta.permissions())?;
    } else {
        fs::copy(src, dst)?;
    }
    Ok(())
}

/// Start the installed launcher with `args` (the caller then exits).
pub fn relaunch(paths: &InstallPaths, args: &[String]) -> Result<u32> {
    let exe = paths.installed_exe();
    let child = Command::new(&exe)
        .args(args)
        .current_dir(&paths.app_dir)
        .spawn()
        .with_context(|| format!("start {}", exe.display()))?;
    Ok(child.id())
}

/// First thing a relaunched launcher does: remove what the swap left.
/// Retries while the old process is still exiting. Returns what was removed.
pub fn post_update(paths: &InstallPaths) -> Result<Vec<PathBuf>> {
    let installed = paths.installed_launcher();
    let leftovers = if cfg!(windows) {
        vec![with_suffix(&installed, ".old.exe"), with_suffix(&installed, ".new.exe")]
    } else {
        let name = installed.file_name().and_then(|n| n.to_str()).unwrap_or("app");
        vec![installed.with_file_name(format!(".{name}.new"))]
    };
    let mut removed = Vec::new();
    for path in leftovers {
        if fs::symlink_metadata(&path).is_err() {
            continue;
        }
        let mut last = None;
        for _ in 0..40 {
            let r = if path.is_dir() { remove_tree(&path) } else { remove_file(&path) };
            match r {
                Ok(()) => {
                    last = None;
                    break;
                }
                Err(e) => last = Some(e),
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        if let Some(e) = last {
            return Err(e);
        }
        removed.push(path);
    }
    if !removed.is_empty() {
        crate::shell::refresh_icons();
    }
    Layout::new(paths.launcher_root()).log(&format!(
        "post-update: running build {}, removed {}",
        crate::roots::LAUNCHER_BUILD_SEQ,
        removed.len()
    ));
    Ok(removed)
}
