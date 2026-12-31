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
//! With files to install from ([`crate::filepacks`]) and no server in reach,
//! [`run_setup_from`] puts this very program there instead.
//!
//! The game root is the folder the player chose ([`run_setup`]'s
//! `install_dir`, checked by [`crate::location`]), else the default.
//!
//! Uninstall removes shortcuts, the uninstall entry, the game root wherever
//! it is (default, chosen or moved), the launcher root, the user log and
//! the installed launcher. Saves (Electron `userData`, never inside the
//! game root) are kept unless [`UninstallOptions::delete_saves`].

use std::fs;
use std::path::{Path, PathBuf};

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

/// The game root a Setup will use: the player's choice (checked, nothing
/// left behind; free space is the front-end's check) or, without one, the
/// existing install's or the default.
/// A different choice over an existing install is refused: that is a move
/// (移动游戏目录 in the launcher), not a second copy of the game.
pub fn setup_install_dir(paths: &InstallPaths, chosen: Option<&Path>) -> Result<PathBuf> {
    let previous = settings::load(&paths.settings_file())
        .ok()
        .filter(|_| paths.settings_file().exists())
        .map(|s| s.install_dir);
    let Some(dir) = chosen else {
        return Ok(previous.unwrap_or_else(|| paths.game_root()));
    };
    if let Some(prev) = previous.filter(|p| crate::location::is_game_root(p)) {
        if !crate::location::same_path(&prev, dir) {
            return Err(fail(
                Kind::Config,
                format!("游戏已经安装在 {}。要换位置，请打开启动器，使用“移动游戏目录”。", prev.display()),
            ));
        }
    }
    // Where the game may go (front-ends add the free-space check with
    // [`crate::location::check_first_install`]; the install itself checks
    // the exact space once it has the manifest).
    let rules = crate::location::Rules::for_this_machine(paths.launcher_owned(), 0);
    crate::location::check(dir, &crate::location::Purpose::Install, &rules, &crate::location::RealDisk)
        .map_err(|p| p.into_error())?;
    Ok(dir.to_path_buf())
}

/// Install the launcher for this user. `game` carries channel, mirrors,
/// download options and root keys; its `root` is ignored: the game goes to
/// `install_dir` (the player's choice, see [`setup_install_dir`]).
pub fn run_setup(
    paths: &InstallPaths,
    game: &Config,
    install_dir: Option<&Path>,
    transport: &dyn Transport,
    progress: &Progress,
) -> Result<SetupReport> {
    run_setup_from(paths, game, install_dir, None, transport, progress)
}

/// [`run_setup`]; `own` is this program ([`selfupdate::own_program`]), which
/// is installed as it is when no server answers or the channel has an older one.
pub fn run_setup_from(
    paths: &InstallPaths,
    game: &Config,
    install_dir: Option<&Path>,
    own: Option<&Path>,
    transport: &dyn Transport,
    progress: &Progress,
) -> Result<SetupReport> {
    let install_dir = setup_install_dir(paths, install_dir)?;
    let cfg = launcher_config(paths, game);
    let (staged, own) = match (selfupdate::stage(&cfg, transport, progress), own) {
        (Err(e), Some(program)) if kind_of(&e) == Kind::Network => {
            crate::logfile::write(&format!("setup: installing this program, no server: {e:#}"));
            (selfupdate::own_build(program), Some(program))
        }
        // The files came before the channel had their release.
        (Ok(staged), Some(program)) if staged.build_seq < selfupdate::own_build(program).build_seq => {
            (selfupdate::own_build(program), Some(program))
        }
        (result, _) => (result?, None),
    };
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
    if let Some(program) = own {
        selfupdate::place_own(paths, program)?;
    } else if existing {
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
        install_dir,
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
        "setup: launcher {} at {}, {} shortcut(s), game root {}",
        staged.build_seq,
        paths.installed_launcher().display(),
        shortcuts.len(),
        s.install_dir.display()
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
    /// Where the saves stay (`None` when they were deleted or never existed).
    pub saves_kept: Option<PathBuf>,
}

#[derive(Clone, Debug, Default)]
pub struct UninstallOptions {
    /// Also delete the game's `userData` (saves, settings, caches). Off by
    /// default; front-ends ask, with "keep" preselected.
    pub delete_saves: bool,
}

fn ensure_idle(root: &Path) -> Result<()> {
    if !root.exists() {
        return Ok(());
    }
    let layout = Layout::new(root);
    if !running_versions(&layout).is_empty() {
        return Err(fail(Kind::GameRunning, "the game is running"));
    }
    LauncherLock::acquire(&layout).map(drop)
}

/// Remove a game root the player chose: only what the launcher put there
/// (a folder the player pointed at is never wiped wholesale), then the
/// folder itself if that left it empty, and a partial move copy next to it.
fn remove_game_root(root: &Path, report: &mut UninstallReport) -> Result<()> {
    for name in crate::location::GAME_ROOT_ENTRIES {
        let p = root.join(name);
        if p.exists() {
            remove_tree(&p)?;
        }
    }
    let partial = {
        let mut n = root.file_name().map(|n| n.to_os_string()).unwrap_or_default();
        n.push(crate::relocate::PARTIAL_SUFFIX);
        root.with_file_name(n)
    };
    remove_tree(&partial)?;
    if fs::remove_dir(root).is_ok() || !root.exists() {
        report.removed.push(root.to_path_buf());
    } else {
        crate::logfile::write(&format!("uninstall: kept {} (other files in it)", root.display()));
    }
    Ok(())
}

/// Every game root this install may have: the default, the one in the
/// settings, and both ends of a move that could not be finished.
fn game_roots(paths: &InstallPaths) -> Vec<PathBuf> {
    let mut roots = vec![paths.game_root()];
    if let Ok(s) = settings::load(&paths.settings_file()) {
        roots.push(s.install_dir);
    }
    if let Ok(Some(j)) = crate::relocate::read_journal(&paths.move_journal()) {
        roots.push(j.from);
        roots.push(j.to);
    }
    let mut unique: Vec<PathBuf> = Vec::new();
    for r in roots {
        if !unique.iter().any(|u| crate::location::same_path(u, &r)) {
            unique.push(r);
        }
    }
    unique
}

/// Remove everything setup and the launcher created; saves only with
/// `opts.delete_saves`.
pub fn uninstall(paths: &InstallPaths, opts: &UninstallOptions) -> Result<UninstallReport> {
    // Settle an interrupted move first, so the game is in one place.
    if let Err(e) = crate::relocate::recover(&paths.settings_file()) {
        crate::logfile::write(&format!("uninstall: interrupted move not settled: {e:#}"));
    }
    let roots = game_roots(paths);
    for root in &roots {
        ensure_idle(root)?;
    }
    ensure_idle(&paths.launcher_root())?;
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
    for root in &roots {
        if !root.exists() {
            continue;
        }
        if crate::location::is_within(root, &paths.data_dir) {
            // The default root lies in the launcher's own data folder.
            remove_tree(root)?;
            report.removed.push(root.clone());
        } else {
            remove_game_root(root, &mut report)?;
        }
    }
    if paths.launcher_root().exists() {
        remove_tree(&paths.launcher_root())?;
        report.removed.push(paths.launcher_root());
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
    let saves = &paths.game_user_data;
    if opts.delete_saves {
        if saves.exists() {
            remove_tree(saves)?;
            report.removed.push(saves.clone());
        }
    } else if saves.exists() {
        report.saves_kept = Some(saves.clone());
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
