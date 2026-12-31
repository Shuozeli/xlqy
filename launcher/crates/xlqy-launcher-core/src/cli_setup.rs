//! Headless commands for setup mode, self-update and uninstall. They work
//! on the per-user install ([`InstallPaths::detect`], `XLQY_INSTALL_BASE`
//! in tests), so none takes `--root`.
//!
//! ```text
//! <bin> paths
//! <bin> setup [--install-dir DIR] [--base-url U]... [--channel C] [--no-handoff] [--payload DIR | --no-payload]
//!       install the launcher, settings (game root: DIR, checked, else the
//!       existing one or the default), shortcuts, uninstall entry; then run
//!       `<installed> cli continue-install` (the game) unless --no-handoff.
//!       With an offline payload (bundled next to / inside this Setup, or
//!       --payload) the launcher and the game come from it and the game is
//!       installed by this process; the hand-off runs only if that failed.
//!       With --file F... the game is installed from these packs by this process.
//! <bin> continue-install          install/update the game from the saved settings
//! <bin> self-update [--base-url U]... [--channel C] [--restart]
//!       stage the channel's launcher build; swap it in if newer than this
//!       process; --restart starts `<installed> cli post-update` and returns
//! <bin> post-update               remove what the swap left behind
//! <bin> uninstall --yes [--delete-saves]
//!       remove everything (the game root wherever it is); saves only with
//!       --delete-saves
//! <bin> check-dir --to DIR        would DIR work as the game root? (prints
//!       the resolved folder, or fails with the Chinese reason)
//! <bin> move --to DIR             移动游戏目录: move the game root to DIR
//! <bin> move-recover              finish or undo an interrupted move
//! ```

use std::process::Command;

use anyhow::{bail, Context, Result};

use crate::cli::{config, out, print_install, Args};
use crate::ops::{self, Config};
use crate::paths::InstallPaths;
use crate::progress::Progress;
use crate::selfupdate::{self, launcher_config, Applied};
use crate::settings;
use crate::error::{kind_of, zh_message};
use crate::setup::{
    install_game_from_payload, run_setup_from, setup_payload, uninstall, use_payload, UninstallOptions,
};
use crate::transport::DefaultTransport;
use crate::roots;

/// Network config: explicit flags win, else the saved launcher settings
/// (after an interrupted move of the game folder is settled).
fn net_config(a: &Args, paths: &InstallPaths) -> Result<Config> {
    if let Err(e) = crate::relocate::recover(&paths.settings_file()) {
        crate::logfile::write(&format!("cli: interrupted move not settled: {e:#}"));
    }
    let mut args = Args {
        root: a.root.clone(),
        base_urls: a.base_urls.clone(),
        channel: a.channel.clone(),
        download: a.download.clone(),
        fetch: a.fetch.clone(),
        threads: a.threads,
        implicit_root: true,
        ..Default::default()
    };
    if let Ok(s) = settings::load(&paths.settings_file()) {
        if args.base_urls.is_empty() {
            args.base_urls = s.base_urls;
        }
        args.channel = args.channel.or(Some(s.channel));
        args.root = args.root.or(Some(s.install_dir));
    }
    config(&args)
}

pub(crate) fn dispatch(command: &str, a: &Args) -> Result<i32> {
    let paths = InstallPaths::detect();
    match command {
        "paths" => {
            out("installed_exe", paths.installed_exe().display());
            out("launcher_root", paths.launcher_root().display());
            out("game_root", paths.game_root().display());
            out("settings", paths.settings_file().display());
            out("game_user_data", paths.game_user_data.display());
            if let Ok(s) = settings::load(&paths.settings_file()) {
                out("install_dir", s.install_dir.display());
            }
            out("running_is_installed", is_installed(&paths));
        }
        "setup" => {
            let mut cfg = net_config(a, &paths)?;
            let payload = setup_payload(&paths, a.payload.as_deref(), a.no_payload)?;
            if let Some(p) = &payload {
                use_payload(&mut cfg, p, a.channel.is_some());
                out("payload", p.dir.display());
                out("payload_game_build_seq", p.marker.game_build_seq);
            }
            let chosen = a.install_dir.as_deref().map(crate::location::resolve_choice);
            if let Some(dir) = &chosen {
                crate::location::check_first_install(dir, paths.launcher_owned(), &crate::location::RealDisk)
                    .map_err(|p| p.into_error())?;
            }
            let own = std::env::current_exe().ok().filter(|_| !a.files.is_empty()).and_then(|exe| selfupdate::own_program(&exe));
            let (transport, progress) = (DefaultTransport::new(), Progress::default());
            let r = run_setup_from(&paths, &cfg, chosen.as_deref(), own.as_deref(), &transport, &progress)?;
            out("launcher_build_seq", r.launcher.build_seq);
            out("launcher_version", &r.launcher.version);
            out("installed_exe", r.installed_exe.display());
            for s in &r.shortcuts {
                out("shortcut", s.display());
            }
            out("uninstall_registered", r.registered_uninstall);
            if !a.files.is_empty() {
                cfg.root = settings::load(&paths.settings_file())?.install_dir;
                crate::cli::install_files(&cfg, a)?;
                return Ok(0);
            }
            if payload.is_some() {
                let t = DefaultTransport::new();
                match install_game_from_payload(&paths, &cfg, &t, &Progress::default()) {
                    Ok((release, report)) => {
                        out("game_from_payload", true);
                        print_install(&release, &report);
                        return Ok(0);
                    }
                    Err(e) => {
                        // Fall back to the normal hand-off (network install;
                        // blobs already verified stay in the cache).
                        out("game_from_payload", false);
                        out("payload_error_kind", kind_of(&e).as_str());
                        out("payload_error", zh_message(&e).replace('\n', " "));
                    }
                }
            }
            if a.no_handoff {
                return Ok(0);
            }
            // Hand off to the freshly installed launcher (design §4.2 step 5).
            let status = Command::new(&r.installed_exe)
                .args(["cli", "continue-install"])
                .current_dir(&paths.app_dir)
                .status()?;
            out("handoff_exit", status.code().unwrap_or(-1));
            return Ok(status.code().unwrap_or(1));
        }
        "continue-install" => {
            let cfg = net_config(a, &paths)?;
            let (release, r) = ops::update(&cfg, &DefaultTransport::new(), &Progress::default())?;
            out("game_root", cfg.root.display());
            print_install(&release, &r);
        }
        "self-update" => {
            let cfg = launcher_config(&paths, &net_config(a, &paths)?);
            let staged = selfupdate::stage(&cfg, &DefaultTransport::new(), &Progress::default())?;
            out("running", roots::LAUNCHER_BUILD_SEQ);
            out("staged", staged.build_seq);
            match selfupdate::apply(&paths, &staged, roots::LAUNCHER_BUILD_SEQ)? {
                Applied::UpToDate(n) => out("applied", format!("up-to-date {n}")),
                Applied::Swapped { from, to } => {
                    out("applied", format!("{from}->{to}"));
                    if a.restart {
                        let args = ["cli".to_string(), "post-update".to_string()];
                        out("relaunched_pid", selfupdate::relaunch(&paths, &args)?);
                    }
                }
            }
        }
        "post-update" => {
            let removed = selfupdate::post_update(&paths)?;
            out("launcher_build_seq", roots::LAUNCHER_BUILD_SEQ);
            out("removed", removed.len());
        }
        "uninstall" => {
            if !a.yes {
                bail!("uninstall removes the game and the launcher (saves are kept unless --delete-saves); pass --yes");
            }
            let r = uninstall(&paths, &UninstallOptions { delete_saves: a.delete_saves })?;
            for p in &r.removed {
                out("removed", p.display());
            }
            for p in &r.deferred {
                out("deferred", p.display());
            }
            if let Some(p) = &r.saves_kept {
                out("saves_kept", p.display());
            }
        }
        "check-dir" => {
            let to = a.to.as_deref().context("check-dir needs --to DIR")?;
            let dir = crate::location::resolve_choice(to);
            crate::location::check_first_install(&dir, paths.launcher_owned(), &crate::location::RealDisk)
                .map_err(|p| p.into_error())?;
            out("install_dir", dir.display());
        }
        "move" => {
            let to = a.to.as_deref().context("move needs --to DIR")?;
            let req = crate::relocate::Request {
                settings_file: &paths.settings_file(),
                to: crate::location::resolve_choice(to),
                launcher_owned: paths.launcher_owned(),
                threads: a.threads.unwrap_or_else(ops::default_threads),
            };
            let m = crate::relocate::move_game(
                &req,
                &crate::location::RealDisk,
                &crate::relocate::RealVolumes,
                &Progress::default(),
                &crate::relocate::NoHooks,
            )?;
            out("from", m.from.display());
            out("to", m.to.display());
            out("method", format!("{:?}", m.method).to_lowercase());
            out("bytes_copied", m.bytes);
        }
        "move-recover" => {
            let r = crate::relocate::recover(&paths.settings_file())?;
            out("recovered", format!("{r:?}"));
        }
        other => bail!("unknown command {other:?}"),
    }
    Ok(0)
}

fn is_installed(paths: &InstallPaths) -> bool {
    std::env::current_exe().is_ok_and(|e| paths.is_installed_exe(&e))
}
