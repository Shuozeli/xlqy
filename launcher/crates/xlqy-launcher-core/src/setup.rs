//! Setup mode and uninstall (design §4.2, §4.8).
//!
//! The downloaded `XLQY-Setup` is the launcher binary itself, run from
//! outside the install location. Setup does not copy itself: it downloads
//! the channel's `launcher` build (fresh bytes, no quarantine / MOTW), puts
//! it at the per-user location ([`crate::paths`]), writes the launcher
//! settings, creates shortcuts and (Windows) the HKCU uninstall entry. The
//! caller then hands off to the installed launcher, which installs the game.
//!
//! A full bundle (完整版, [`crate::offline`]) carries a payload: `game.payload`
//! is then set, the launcher is installed from it, and the caller installs
//! the game in the same process with [`install_game_from_payload`] (the
//! payload may sit inside a translocated Setup bundle that disappears when
//! Setup exits, so it is not handed to the installed launcher).
//!
//! Uninstall removes shortcuts, the uninstall entry, the game root, the
//! launcher root, the user log and the installed launcher; saves (Electron `userData`)
//! are never touched.

use std::fs;
use std::path::PathBuf;

use anyhow::Result;

use crate::error::{fail, kind_of, Kind};
use crate::fsutil::{remove_file, remove_tree};
use crate::layout::Layout;
use crate::ops::Config;
use crate::paths::InstallPaths;
use crate::progress::Progress;
use crate::running::{running_versions, LauncherLock};
use crate::selfupdate::{self, launcher_config, Staged};
use crate::settings::{self, Settings};
use crate::shell;
use crate::transport::Transport;

#[derive(Clone, Debug)]
pub struct SetupReport {
    pub launcher: Staged,
    pub installed_exe: PathBuf,
    pub shortcuts: Vec<PathBuf>,
    pub registered_uninstall: bool,
}

/// Install the launcher for this user. `game` carries channel, mirrors,
/// download options and root keys; its `root` is replaced by the per-user
/// game root.
pub fn run_setup(
    paths: &InstallPaths,
    game: &Config,
    transport: &dyn Transport,
    progress: &Progress,
) -> Result<SetupReport> {
    let cfg = launcher_config(paths, game);
    let staged = selfupdate::stage(&cfg, transport, progress)?;
    // A Setup must not install a launcher older than itself (replayed or
    // stale channel) unless the channel explicitly allows the downgrade.
    if staged.build_seq < game.launcher_build_seq && !staged.allow_downgrade {
        return Err(fail(
            Kind::Downgrade,
            format!(
                "channel offers launcher {}, setup is {}",
                staged.build_seq, game.launcher_build_seq
            ),
        ));
    }
    let existing = paths.installed_launcher().exists();
    if existing {
        // Re-running Setup over an install: same swap as a self-update.
        selfupdate::apply(paths, &staged, 0)?;
    } else {
        selfupdate::place(paths, &staged)?;
    }
    // Re-running Setup over an install (e.g. a newer Setup downloaded from
    // the site) keeps the player's install location and language, so the
    // installed game is found and updated instead of downloaded again.
    let previous = settings::load(&paths.settings_file()).ok().filter(|_| paths.settings_file().exists());
    let s = Settings {
        install_dir: previous.as_ref().map_or_else(|| paths.game_root(), |p| p.install_dir.clone()),
        channel: game.channel.clone(),
        base_urls: game.base_urls.clone(),
        concurrency: game.download.concurrency,
        limit_rate: game.download.limit_rate,
        locale: previous.and_then(|p| p.locale),
    };
    settings::save(&paths.settings_file(), &s)?;
    // Shortcuts are a convenience: one that cannot be made (blocked
    // PowerShell, a policy-locked desktop, ...) is logged, never fatal.
    let mut shortcuts = Vec::new();
    for attempt in shell::create_shortcuts(paths) {
        match attempt {
            Ok(p) => shortcuts.push(p),
            Err(e) => Layout::new(paths.launcher_root()).log(&format!("setup: shortcut skipped: {e:#}")),
        }
    }
    let listed: String = shortcuts.iter().map(|p| format!("{}\n", p.display())).collect();
    crate::fsutil::write_durable(&paths.shortcuts_file(), listed.as_bytes())?;
    let registered_uninstall = shell::register_uninstall(paths, &staged.version)?;
    Layout::new(paths.launcher_root()).log(&format!(
        "setup: launcher {} at {}, {} shortcut(s)",
        staged.build_seq,
        paths.installed_launcher().display(),
        shortcuts.len()
    ));
    Ok(SetupReport {
        launcher: staged,
        installed_exe: paths.installed_exe(),
        shortcuts,
        registered_uninstall,
    })
}

/// The payload Setup should use: `explicit` (`--payload`), else the bundled
/// one ([`crate::offline::locate`]), unless `disabled` or this process is
/// the installed launcher (only a Setup carries a bundle).
pub fn setup_payload(
    paths: &InstallPaths,
    explicit: Option<&std::path::Path>,
    disabled: bool,
) -> Result<Option<crate::offline::Payload>> {
    if disabled {
        return Ok(None);
    }
    if let Some(dir) = explicit {
        return crate::offline::open(dir).map(Some);
    }
    let installed = std::env::current_exe().is_ok_and(|e| paths.is_installed_exe(&e));
    Ok(if installed { None } else { crate::offline::locate() })
}

/// Point a Setup config at `payload`: its channel (unless one was given
/// explicitly) and its directory as the release source and blob seed.
pub fn use_payload(cfg: &mut Config, payload: &crate::offline::Payload, explicit_channel: bool) {
    if !explicit_channel {
        cfg.channel = payload.marker.channel.clone();
    }
    cfg.payload = Some(payload.dir.clone());
}

/// After [`run_setup`] with a payload: install the game into the saved
/// install location from the payload (blobs it lacks, or that do not
/// verify, come from the network).
pub fn install_game_from_payload(
    paths: &InstallPaths,
    game: &Config,
    transport: &dyn Transport,
    progress: &Progress,
) -> Result<(crate::remote::Release, crate::install::InstallReport)> {
    let s = settings::load(&paths.settings_file())?;
    let cfg = Config {
        root: s.install_dir,
        ..game.clone()
    };
    progress.begin();
    crate::ops::update(&cfg, transport, progress)
}

#[derive(Clone, Debug, Default)]
pub struct UninstallReport {
    pub removed: Vec<PathBuf>,
    /// Windows: the running installed exe is deleted after this process exits.
    pub deferred: Vec<PathBuf>,
}

fn ensure_idle(root: PathBuf) -> Result<()> {
    if !root.exists() {
        return Ok(());
    }
    let layout = Layout::new(root);
    if !running_versions(&layout).is_empty() {
        return Err(fail(Kind::GameRunning, "the game is running"));
    }
    match LauncherLock::acquire(&layout) {
        Ok(_lock) => Ok(()),
        Err(e) if kind_of(&e) == Kind::Busy => Err(e),
        Err(e) => Err(e),
    }
}

/// Remove everything setup and the launcher created, except saves.
pub fn uninstall(paths: &InstallPaths) -> Result<UninstallReport> {
    ensure_idle(paths.game_root())?;
    ensure_idle(paths.launcher_root())?;
    // A game root moved elsewhere in the settings is removed too.
    let custom_root = settings::load(&paths.settings_file())
        .ok()
        .map(|s| s.install_dir)
        .filter(|d| *d != paths.game_root() && d.join("state").join("installed.xst").exists());
    let mut report = UninstallReport::default();
    let listed = fs::read_to_string(paths.shortcuts_file()).unwrap_or_default();
    for line in listed.lines().filter(|l| !l.trim().is_empty()) {
        let p = PathBuf::from(line);
        if p.exists() {
            remove_file(&p)?;
            report.removed.push(p);
        }
    }
    shell::unregister_uninstall(paths)?;
    let mut trees = vec![paths.game_root(), paths.launcher_root()];
    trees.extend(custom_root);
    for tree in trees {
        if tree.exists() {
            remove_tree(&tree)?;
            report.removed.push(tree);
        }
    }
    // The user log (`logfile`) goes too; on Windows it lives in the data dir.
    let logs = crate::logfile::log_dir();
    if logs.exists() {
        // Best effort: a log another process is still writing (or that
        // vanished meanwhile) must not fail the whole uninstall.
        if remove_tree(&logs).is_ok() || !logs.exists() {
            report.removed.push(logs);
        }
    }
    let _ = fs::remove_dir(&paths.data_dir); // only if empty
    let installed = paths.installed_launcher();
    let me = std::env::current_exe().ok();
    let running_installed = me.as_deref().is_some_and(|e| paths.is_installed_exe(e));
    if running_installed && cfg!(windows) {
        shell::delete_after_exit(&installed, &paths.app_dir)?;
        report.deferred.push(installed);
    } else if installed.exists() {
        remove_tree(&installed).or_else(|_| remove_file(&installed))?;
        report.removed.push(installed);
        if cfg!(windows) {
            // `Programs\XLQY` is ours (left-over `.old.exe` included);
            // `~/Applications` on macOS is not.
            remove_tree(&paths.app_dir)?;
        }
    }
    Ok(report)
}
