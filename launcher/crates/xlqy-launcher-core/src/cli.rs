//! Headless front-end (scripted E2E, support). Same code paths as the UI.
//!
//! ```text
//! <bin> status   --root R
//! <bin> check    --root R [--base-url U]... [--backup-base-url U]... [--channel C]
//! <bin> quick-check --root R [--base-url U]... [--channel C]   (window start-up check)
//! <bin> install  --root R [--base-url U]... [--channel C] [--payload DIR] [--concurrency N]
//!                [--limit-rate BYTES_PER_S] [--retries N] [--backoff-ms MS] [--threads N]
//!                [--fetch-attempts N] [--fetch-backoff-ms MS]   (keys/channel; the
//!                manifest is downloaded like a blob: --retries / --backoff-ms)
//! <bin> files    --root R --file F... [--fetch-missing] [install options]
//!                (从文件安装: without --fetch-missing it stops when the files lack something)
//! <bin> verify   --root R [--repair --base-url U...]
//! <bin> launch   --root R [--wait] [-- extra game args]
//! <bin> recover  --root R
//! <bin> webview2-check [--no-dialog]
//! <bin> roots
//! <bin> logs [--root R]        (查看日志: redacted diagnostics + log tails)
//! <bin> paths | setup [--install-dir DIR] [--no-handoff] | continue-install
//!       | self-update [--restart] | post-update | uninstall --yes [--delete-saves]
//!       | check-dir --to DIR | move --to DIR | move-recover   (see `cli_setup`)
//! ```
//! Without `--backup-base-url`, the built-in backup mirror is used only
//! when the bases are the default CDN (`mirrors::builtin_backups`).
//! Output is `key=value` lines on stdout; failures print `error_kind=` and a
//! Chinese `error=` line on stderr and exit with `Kind::exit_code()`.

use std::path::PathBuf;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use xlqy_dist_core::hex_hash;

use crate::download::DownloadOptions;
use crate::error::{kind_of, zh_message};
use crate::launch::{launch, LaunchOptions};
use crate::layout::Layout;
use crate::ops::{self, Config};
use crate::progress::Progress;
use crate::recovery::recover;
use crate::remote::RetryPolicy;
use crate::transport::DefaultTransport;
use crate::{current_platform, remote, roots, webview2};

#[derive(Default)]
pub(crate) struct Args {
    pub root: Option<PathBuf>,
    pub base_urls: Vec<String>,
    pub backup_base_urls: Vec<String>,
    pub channel: Option<String>,
    pub download: DownloadOptions,
    pub fetch: RetryPolicy,
    pub threads: Option<usize>,
    pub repair: bool,
    pub wait: bool,
    pub no_dialog: bool,
    pub restart: bool,
    pub yes: bool,
    pub no_handoff: bool,
    /// `--payload DIR`: install from this offline payload (`install`,
    /// `setup`); `--no-payload`: Setup ignores a bundled payload.
    pub payload: Option<PathBuf>,
    pub no_payload: bool,
    /// `--file F`: a pack to install from (`files`, `setup`).
    pub files: Vec<PathBuf>,
    pub fetch_missing: bool,
    /// `setup --install-dir DIR`: the game root the player chose.
    pub install_dir: Option<PathBuf>,
    /// `move --to DIR` / `check-dir --to DIR`: target game root.
    pub to: Option<PathBuf>,
    /// `uninstall --yes --delete-saves`: also delete the saves.
    pub delete_saves: bool,
    /// Commands working on the per-user install (`paths`): no `--root`.
    pub implicit_root: bool,
    pub extra: Vec<String>,
}

fn parse(args: &[String]) -> Result<Args> {
    let mut a = Args::default();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = || it.next().cloned().with_context(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--root" => a.root = Some(PathBuf::from(value()?)),
            "--base-url" => a.base_urls.push(value()?),
            "--backup-base-url" => a.backup_base_urls.push(value()?),
            "--channel" => a.channel = Some(value()?),
            "--concurrency" => a.download.concurrency = value()?.parse()?,
            "--limit-rate" => a.download.limit_rate = Some(value()?.parse()?),
            "--retries" => a.download.attempts_per_mirror = value()?.parse()?,
            "--backoff-ms" => a.download.backoff_base = Duration::from_millis(value()?.parse()?),
            "--fetch-attempts" => a.fetch.attempts = value()?.parse()?,
            "--fetch-backoff-ms" => a.fetch.backoff_base = Duration::from_millis(value()?.parse()?),
            "--threads" => a.threads = Some(value()?.parse()?),
            "--repair" => a.repair = true,
            "--wait" => a.wait = true,
            "--no-dialog" => a.no_dialog = true,
            "--restart" => a.restart = true,
            "--yes" => a.yes = true,
            "--no-handoff" => a.no_handoff = true,
            "--payload" => a.payload = Some(PathBuf::from(value()?)),
            "--no-payload" => a.no_payload = true,
            "--file" => a.files.push(PathBuf::from(value()?)),
            "--fetch-missing" => a.fetch_missing = true,
            "--install-dir" => a.install_dir = Some(PathBuf::from(value()?)),
            "--to" => a.to = Some(PathBuf::from(value()?)),
            "--delete-saves" => a.delete_saves = true,
            "--" => {
                a.extra = it.cloned().collect();
                break;
            }
            other => bail!("unknown argument {other:?}"),
        }
    }
    Ok(a)
}

pub(crate) fn config(a: &Args) -> Result<Config> {
    Ok(Config {
        roots: roots::embedded_roots()?,
        ..config_local(a)?
    })
}

pub(crate) fn out(key: &str, value: impl std::fmt::Display) {
    println!("{key}={value}");
}

/// Run one command; returns the process exit code.
pub fn run(args: &[String]) -> i32 {
    match dispatch(args) {
        Ok(code) => code,
        Err(err) => {
            let kind = kind_of(&err);
            eprintln!("error_kind={}", kind.as_str());
            eprintln!("error={}", zh_message(&err).replace('\n', " "));
            crate::logfile::write(&format!("cli: failed: {err:#}"));
            eprintln!("log_file={}", crate::logfile::log_file().display());
            kind.exit_code()
        }
    }
}

fn dispatch(args: &[String]) -> Result<i32> {
    let (command, rest) = args.split_first().context("missing command (status|check|install|verify|launch|recover|webview2-check|roots)")?;
    let a = parse(rest)?;
    match command.as_str() {
        "status" => {
            let layout = Layout::new(a.root.clone().context("--root is required")?);
            let s = ops::status(&layout)?;
            out("platform", current_platform().as_str());
            match &s.current {
                Some(c) => {
                    out("current", c.build_seq);
                    out("current_version", &c.version);
                    out("current_manifest", hex_hash(&c.manifest_sha256));
                }
                None => out("current", "none"),
            }
            out("previous", s.previous.map_or("none".into(), |p| p.build_seq.to_string()));
            out("running", format!("{:?}", s.running));
            out("open_transaction", s.open_transaction.map_or("none".into(), |n| n.to_string()));
            let mut versions: Vec<String> = std::fs::read_dir(layout.versions())
                .map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect())
                .unwrap_or_default();
            versions.sort();
            out("version_dirs", versions.join(","));
        }
        "check" => {
            let cfg = config(&a)?;
            let progress = Progress::default();
            let c = ops::check(&cfg, &DefaultTransport::new(), &progress)?;
            out("retries", progress.snapshot().retries);
            out("channel_seq", c.release.pointer.seq);
            out("available", c.release.manifest.build_seq);
            out("available_version", &c.release.manifest.version);
            out("installed", c.installed.map_or("none".into(), |i| i.build_seq.to_string()));
            out("update_available", c.update_available);
            out("expired", c.release.expired);
        }
        "quick-check" => {
            // The launcher window's start-up check (keys + pointer only).
            let cfg = config(&a)?;
            let progress = Progress::default();
            let c = ops::check_pointer(&cfg, &DefaultTransport::new(), &progress)?;
            out("channel_seq", c.pointer.pointer.seq);
            out("available", c.pointer.entry.build_seq);
            out("available_version", &c.pointer.entry.version);
            out("installed", c.installed.map_or("none".into(), |i| i.build_seq.to_string()));
            out("update_available", c.update_available);
            out("expired", c.pointer.expired);
            out("retries", progress.snapshot().retries);
        }
        "install" => {
            let cfg = config(&a)?;
            let progress = Progress::default();
            let (release, r) = ops::update(&cfg, &DefaultTransport::new(), &progress)?;
            print_install(&release, &r);
            out("retries", progress.snapshot().retries);
        }
        "files" => install_files(&config(&a)?, &a)?,
        "verify" => {
            // Repair trusts the locally stored (already verified) manifest.
            let cfg = config_local(&a)?;
            let transport = DefaultTransport::new();
            let t: Option<&dyn crate::transport::Transport> = a.repair.then_some(&transport as _);
            let r = ops::verify(&cfg, t, &Progress::default())?;
            out("build_seq", r.build_seq);
            out("entries", r.entries);
            out("bad", r.bad.len());
            for b in r.bad.iter().take(20) {
                out("bad_entry", format!("{} ({})", b.path, b.reason));
            }
            out("repaired", r.repaired);
            out("blobs_fetched", r.blobs_fetched);
            if !a.repair && !r.bad.is_empty() {
                return Ok(crate::error::Kind::Integrity.exit_code());
            }
        }
        "launch" => {
            let layout = Layout::new(a.root.clone().context("--root is required")?);
            let opts = LaunchOptions { extra_args: a.extra.clone(), wait: a.wait };
            let l = launch(&layout, &opts)?;
            out("pid", l.pid);
            out("build_seq", l.build_seq);
            out("version", &l.version);
            out("executable", l.executable.display());
            out("content_dir", l.content_dir.map_or("none".into(), |d| d.display().to_string()));
            if let Some(code) = l.exit_code {
                out("exit_code", code);
            }
        }
        "recover" => {
            let layout = Layout::new(a.root.clone().context("--root is required")?);
            out("recovered", format!("{:?}", recover(&layout)?));
        }
        "webview2-check" => {
            out("webview2", format!("{:?}", webview2::detect()));
            if let Err(code) = webview2::ensure_before_window(!a.no_dialog) {
                return Ok(code);
            }
        }
        "logs" => {
            // 复制日志 for support without the window: the same redacted
            // report (header + log tails) on stdout.
            let paths = crate::paths::InstallPaths::detect();
            let mut s = crate::settings::load(&paths.settings_file()).unwrap_or_default();
            if let Some(root) = &a.root {
                s.install_dir = root.clone();
            }
            if !a.base_urls.is_empty() {
                s.base_urls = a.base_urls.clone();
            }
            let info = crate::diagnostics::collect(&s, env!("CARGO_PKG_VERSION").to_string(), None);
            print!("{}", crate::diagnostics::build(&info, &crate::diagnostics::Redactor::for_user()).text());
        }
        "roots" => {
            out("root_key_ids", roots::embedded_root_ids().join(","));
            out("launcher_build_seq", roots::LAUNCHER_BUILD_SEQ);
            out("offline_payload", crate::offline::SUPPORT_TAG);
        }
        other => return crate::cli_setup::dispatch(other, &a),
    }
    Ok(0)
}

/// 从文件安装 without the window.
pub(crate) fn install_files(cfg: &Config, a: &Args) -> Result<()> {
    use crate::filepacks::{check_installed, install_prepared, open_pack, prepare, Step};
    let (transport, progress) = (DefaultTransport::new(), Progress::default());
    let packs = a.files.iter().map(|path| open_pack(path)).collect::<Result<Vec<_>>>()?;
    let prepared = prepare(cfg, &packs, &transport, &progress)?;
    out("step", format!("{:?}", prepared.step).to_lowercase());
    out("build_seq", prepared.release.manifest.build_seq);
    out("pack_bytes", prepared.pack_bytes);
    out("missing_bytes", prepared.missing_bytes);
    match prepared.step {
        Step::Nothing => {}
        Step::Check => {
            let r = check_installed(cfg, &packs, &transport, &progress)?;
            out("bad", r.bad.len());
            out("repaired", r.repaired);
            out("blobs_fetched", r.blobs_fetched);
        }
        Step::Install if prepared.missing_bytes > 0 && !a.fetch_missing => out("installed", false),
        Step::Install => {
            let r = install_prepared(cfg, &packs, &prepared, &transport, &progress)?;
            out("installed", true);
            print_install(&prepared.release, &r);
        }
    }
    Ok(())
}

/// Config for local-only commands (no root keys needed).
pub(crate) fn config_local(a: &Args) -> Result<Config> {
    let base_urls = if a.base_urls.is_empty() {
        vec![remote::DEFAULT_BASE_URL.to_string()]
    } else {
        a.base_urls.clone()
    };
    let backup_urls = if a.backup_base_urls.is_empty() {
        crate::mirrors::builtin_backups(&base_urls)
    } else {
        a.backup_base_urls.clone()
    };
    Ok(Config {
        root: match &a.root {
            Some(r) => r.clone(),
            None if a.implicit_root => crate::paths::InstallPaths::detect().game_root(),
            None => anyhow::bail!("--root is required"),
        },
        base_urls,
        backup_urls,
        channel: a.channel.clone().unwrap_or_else(|| "stable".into()),
        product: xlqy_dist_core::model::Product::Game,
        platform: current_platform(),
        download: DownloadOptions { choose: Some(Default::default()), ..a.download.clone() },
        fetch: a.fetch.clone(),
        threads: a.threads.unwrap_or_else(ops::default_threads),
        roots: xlqy_dist_core::envelope::TrustedKeys { keys: vec![], threshold: 1 },
        launcher_build_seq: roots::LAUNCHER_BUILD_SEQ,
        payload: a.payload.clone(),
    })
}

pub(crate) fn print_install(release: &remote::Release, r: &crate::install::InstallReport) {
    out("channel_seq", release.pointer.seq);
    out("from", r.from.map_or("none".into(), |n| n.to_string()));
    out("to", r.to);
    out("up_to_date", r.up_to_date);
    out("blobs_needed", r.blobs_needed);
    out("blobs_from_cache", r.blobs_from_cache);
    out("blobs_fetched", r.blobs_fetched);
    out("bytes_fetched", r.bytes_fetched);
    out("blobs_seeded", r.blobs_seeded);
    out("bytes_seeded", r.bytes_seeded);
    out("seed_rejected", r.seed_rejected);
    out("files_reused", r.files_reused);
    out("files_written", r.files_written);
    out("refetched_after_verify", r.refetched_after_verify);
    out("segments_local", r.segments_local);
    let methods: Vec<String> = r.reuse_methods.iter().map(|(k, n)| format!("{k}:{n}")).collect();
    out("reuse_methods", methods.join(","));
    out("game_running", r.game_running);
}
