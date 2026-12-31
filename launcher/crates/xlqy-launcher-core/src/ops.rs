//! High-level operations shared by the Tauri UI and the headless CLI:
//! status, check for updates, install/update, verify/repair.

use std::path::PathBuf;

use anyhow::Result;
use xlqy_dist_core::envelope::TrustedKeys;
use xlqy_dist_core::model::{Platform, Product};

use crate::download::DownloadOptions;
use crate::install::{install, InstallOptions, InstallReport};
use crate::journal;
use crate::layout::Layout;
use crate::mirrors::{Health, Tiers};
use crate::progress::{Phase, Progress};
use crate::recovery::{load_trust, persist_trust};
use crate::remote::{fetch_pointer_with, fetch_release_with, Fetch, PointerCheck, Release, RetryPolicy};
use crate::repair::{verify_and_repair, RepairReport};
use crate::running::running_versions;
use crate::state::{self, Installed};
use crate::transport::Transport;

#[derive(Clone)]
pub struct Config {
    pub root: PathBuf,
    pub base_urls: Vec<String>,
    /// Backup mirrors (design §4.9): used for a file only after it failed
    /// on the primaries. Front-ends pass [`crate::mirrors::builtin_backups`]
    /// of `base_urls`; the pointer's signed `backup_base_urls` and the
    /// remembered ones are added.
    pub backup_urls: Vec<String>,
    pub channel: String,
    /// `Game` for the game root, `Launcher` for the launcher's own root.
    pub product: Product,
    pub platform: Platform,
    pub download: DownloadOptions,
    /// Retries for keys / channel pointer / manifest.
    pub fetch: RetryPolicy,
    pub threads: usize,
    pub roots: TrustedKeys,
    pub launcher_build_seq: u64,
    /// Offline payload directory ([`crate::offline`]): [`update`] installs
    /// the payload's (verified) release and seeds blobs from it; if its
    /// chain does not verify (or is older than what this root accepted),
    /// the network release is installed, still seeding matching blobs.
    pub payload: Option<PathBuf>,
}

impl Config {
    /// The game config the launcher window uses: everything from the saved
    /// settings, the game root included (the folder the player chose or
    /// moved the game to). Update, repair, the XSF conversion and launch all
    /// go through this, so none of them can fall back to the default root.
    pub fn from_settings(s: &crate::settings::Settings, roots: TrustedKeys, launcher_build_seq: u64) -> Self {
        Self {
            root: s.install_dir.clone(),
            backup_urls: crate::mirrors::builtin_backups(&s.base_urls),
            base_urls: s.base_urls.clone(),
            channel: s.channel.clone(),
            product: Product::Game,
            platform: crate::current_platform(),
            download: DownloadOptions {
                concurrency: s.concurrency,
                limit_rate: s.limit_rate,
                choose: Some(Default::default()),
                ..Default::default()
            },
            fetch: RetryPolicy::default(),
            threads: default_threads(),
            roots,
            launcher_build_seq,
            payload: None,
        }
    }

    pub fn layout(&self) -> Layout {
        Layout::new(&self.root)
    }
    pub fn install_options(&self) -> InstallOptions {
        let mut download = self.download.clone();
        if let Some(dir) = &self.payload {
            download.seeds.push(dir.clone());
            download.seeds.extend(crate::offline::other_parts(dir));
        }
        InstallOptions {
            download,
            threads: self.threads,
            launcher_build_seq: self.launcher_build_seq,
            product: self.product,
            platform: self.platform,
            channel: self.channel.clone(),
        }
    }
}

pub fn default_threads() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get().min(8))
        .unwrap_or(4)
}

#[derive(Clone, Debug, Default)]
pub struct LocalStatus {
    pub current: Option<Installed>,
    pub previous: Option<Installed>,
    pub channel: Option<String>,
    pub running: Vec<u64>,
    pub open_transaction: Option<u64>,
}

/// Local-only status (never touches the network).
pub fn status(layout: &Layout) -> Result<LocalStatus> {
    let st = state::load(&layout.state_file())?;
    Ok(LocalStatus {
        current: st.as_ref().and_then(|s| s.current.clone()),
        previous: st.as_ref().and_then(|s| s.previous.clone()),
        channel: st.map(|s| s.channel),
        running: running_versions(layout),
        open_transaction: journal::read(&layout.journal())?.map(|j| j.build_seq),
    })
}

#[derive(Clone, Debug)]
pub struct Check {
    pub release: Release,
    pub installed: Option<Installed>,
    pub update_available: bool,
}

/// Signed-chain fetch for `cfg` (retries per `cfg.fetch`, progress, local
/// manifest cache), then remember the pointer's signed mirror list.
pub(crate) fn fetch_verified(
    cfg: &Config,
    layout: &Layout,
    transport: &dyn Transport,
    progress: &Progress,
    trust: &mut xlqy_dist_core::trust::TrustState,
    health: &Health,
) -> Result<Release> {
    let tiers = small_file_tiers(cfg, layout);
    let fetch = Fetch {
        transport,
        policy: cfg.fetch.clone(),
        progress: Some(progress),
        local_manifests: Some(layout.manifests()),
        backup_bases: tiers.backup,
        health: health.clone(),
        manifest_download: Some(cfg.download.clone()),
    };
    let release = fetch_release_with(
        &fetch,
        &tiers.primary,
        &cfg.channel,
        cfg.product,
        cfg.platform,
        &cfg.roots,
        trust,
    )?;
    remember_mirrors(layout, &release.pointer);
    Ok(release)
}

/// The release in the offline payload `dir`, verified exactly like a
/// network one (roots, signatures, digests, replay state in `trust`). Its
/// blobs are fetched from the configured (and remembered) bases, then the
/// pointer's signed `base_urls`, when the payload lacks them or they are
/// corrupt.
fn payload_release(
    cfg: &Config,
    layout: &Layout,
    dir: &std::path::Path,
    trust: &mut xlqy_dist_core::trust::TrustState,
) -> Result<Release> {
    let transport = crate::offline::DirTransport::new(dir);
    let release = local_release(cfg, &transport, &cfg.channel, trust)?;
    remember_mirrors(layout, &release.pointer);
    Ok(release)
}

/// The release that `transport` serves from this computer
/// ([`crate::offline::PAYLOAD_BASE`]), verified like a network one.
pub(crate) fn local_release(
    cfg: &Config,
    transport: &dyn Transport,
    channel: &str,
    trust: &mut xlqy_dist_core::trust::TrustState,
) -> Result<Release> {
    let fetch = Fetch {
        transport,
        policy: RetryPolicy {
            attempts: 1,
            backoff_base: std::time::Duration::ZERO,
            backoff_max: std::time::Duration::ZERO,
            primary_rounds: 0,
        },
        progress: None,
        local_manifests: None,
        backup_bases: Vec::new(),
        health: Health::default(),
        manifest_download: None,
    };
    let bases = [crate::offline::PAYLOAD_BASE.to_string()];
    let mut release = fetch_release_with(
        &fetch,
        &bases,
        channel,
        cfg.product,
        cfg.platform,
        &cfg.roots,
        trust,
    )?;
    let small = small_file_tiers(cfg, &cfg.layout());
    let tiers = Tiers::build(
        &small.primary,
        &release.pointer.base_urls,
        small.backup.iter().chain(&release.pointer.backup_base_urls),
    );
    release.mirrors = tiers.primary;
    release.backup_mirrors = tiers.backup;
    Ok(release)
}

/// The mirror health of one operation (check / update): cooldowns, the
/// slow-primary policy and the region, detected in the background from
/// the first primary and backup ([`crate::region`]) when a backup exists.
/// The decision is per operation and re-evaluated while it downloads.
pub fn operation_health(cfg: &Config, layout: &Layout) -> Health {
    let choose = cfg.download.choose;
    let health = Health::new(cfg.download.mirror_cooldown).with_slow_policy(cfg.download.slow).with_choice(choose);
    let tiers = small_file_tiers(cfg, layout);
    if !tiers.backup.is_empty() && choose.is_none() {
        health.region.detect(cfg.download.region, tiers.primary.first().map(String::as_str), tiers.backup.first().map(String::as_str));
    }
    health
}

/// Where `keys.xsg` and the channel pointer are fetched: the configured
/// bases, then the mirrors named by the last verified (signed) pointer. A
/// mirror added to the channel (e.g. one in mainland China) is therefore
/// used for everything from the second start on, without a launcher
/// rebuild; whatever it serves is still verified against the root keys and
/// the replay/rollback state.
pub fn small_file_bases(cfg: &Config, layout: &Layout) -> Vec<String> {
    small_file_tiers(cfg, layout).primary
}

/// [`small_file_bases`] plus the backups: `cfg.backup_urls`, then the
/// backups remembered from the last verified pointer. A remembered primary
/// that is now listed as a backup is a backup.
pub fn small_file_tiers(cfg: &Config, layout: &Layout) -> Tiers {
    let backups = remembered_backups(layout);
    Tiers::build(
        &cfg.base_urls,
        &remembered_mirrors(layout),
        cfg.backup_urls.iter().chain(&backups),
    )
}

const MIRRORS_FORMAT: &str = "format=xlqy-launcher-mirrors-1";

/// `<root>/state/mirrors.txt`: `base_url=` lines copied from the last
/// verified channel pointer. Unknown formats and non-HTTP(S) values are
/// ignored (the configured bases still work).
pub fn remembered_mirrors(layout: &Layout) -> Vec<String> {
    remembered(layout, "base_url=")
}

/// `backup_url=` lines of `mirrors.txt` (the pointer's signed
/// `backup_base_urls`). Launchers up to build 4 read only `base_url=`
/// lines and skip these, so they never use a backup.
pub fn remembered_backups(layout: &Layout) -> Vec<String> {
    remembered(layout, "backup_url=")
}

fn remembered(layout: &Layout, prefix: &str) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(layout.mirrors_file()) else {
        return Vec::new();
    };
    let mut lines = text.lines();
    if lines.next() != Some(MIRRORS_FORMAT) {
        layout.log("mirrors.txt: unknown format, ignored");
        return Vec::new();
    }
    lines
        .filter_map(|l| l.strip_prefix(prefix))
        .filter(|u| u.starts_with("https://") || u.starts_with("http://"))
        .map(str::to_string)
        .collect()
}

pub(crate) fn remember_mirrors(layout: &Layout, pointer: &xlqy_dist_core::model::ChannelPointer) {
    let (mirrors, backups) = (&pointer.base_urls, &pointer.backup_base_urls);
    if remembered_mirrors(layout) == *mirrors && remembered_backups(layout) == *backups {
        return;
    }
    let mut text = format!("{MIRRORS_FORMAT}\n");
    for m in mirrors.iter().filter(|m| !m.contains('\n')) {
        text.push_str(&format!("base_url={m}\n"));
    }
    for m in backups.iter().filter(|m| !m.contains('\n')) {
        text.push_str(&format!("backup_url={m}\n"));
    }
    let _ = std::fs::create_dir_all(layout.state_dir());
    if let Err(e) = crate::fsutil::write_durable(&layout.mirrors_file(), text.as_bytes()) {
        layout.log(&format!("mirrors.txt: not saved: {e:#}"));
    }
}

/// Result of the quick check ([`check_pointer`]).
#[derive(Clone, Debug)]
pub struct QuickCheck {
    pub pointer: PointerCheck,
    pub installed: Option<Installed>,
    pub update_available: bool,
}

/// Start-up check: verify `keys.xsg` + the channel pointer only (two small
/// files, with retries) and compare the channel's manifest digest with the
/// installed one. Records the accepted `seq` values.
pub fn check_pointer(cfg: &Config, transport: &dyn Transport, progress: &Progress) -> Result<QuickCheck> {
    progress.set_phase(Phase::Checking);
    let layout = cfg.layout();
    let mut trust = load_trust(&layout)?;
    let tiers = small_file_tiers(cfg, &layout);
    let fetch = Fetch {
        transport,
        policy: cfg.fetch.clone(),
        progress: Some(progress),
        local_manifests: None,
        backup_bases: tiers.backup,
        health: operation_health(cfg, &layout),
        manifest_download: None,
    };
    let pointer = fetch_pointer_with(
        &fetch,
        &tiers.primary,
        &cfg.channel,
        cfg.product,
        cfg.platform,
        &cfg.roots,
        &mut trust,
    )?;
    remember_mirrors(&layout, &pointer.pointer);
    persist_trust(&layout, cfg.product, cfg.platform, &cfg.channel, &trust)?;
    let installed = status(&layout)?.current;
    let update_available = installed
        .as_ref()
        .is_none_or(|c| c.manifest_sha256 != pointer.entry.manifest_sha256);
    progress.set_phase(Phase::Idle);
    Ok(QuickCheck {
        pointer,
        installed,
        update_available,
    })
}

/// Verify the remote chain and record the accepted `seq` values.
pub fn check(cfg: &Config, transport: &dyn Transport, progress: &Progress) -> Result<Check> {
    progress.set_phase(Phase::Checking);
    let layout = cfg.layout();
    let mut trust = load_trust(&layout)?;
    let health = operation_health(cfg, &layout);
    let release = fetch_verified(cfg, &layout, transport, progress, &mut trust, &health)?;
    persist_trust(&layout, cfg.product, cfg.platform, &cfg.channel, &trust)?;
    let installed = status(&layout)?.current;
    let update_available = installed
        .as_ref()
        .is_none_or(|c| c.manifest_sha256 != release.manifest_sha256);
    progress.set_phase(Phase::Idle);
    Ok(Check {
        release,
        installed,
        update_available,
    })
}

/// Check, then install the channel's build if it differs from `current`.
pub fn update(
    cfg: &Config,
    transport: &dyn Transport,
    progress: &Progress,
) -> Result<(Release, InstallReport)> {
    progress.set_phase(Phase::Checking);
    let layout = cfg.layout();
    let mut trust = load_trust(&layout)?;
    let from_payload = match cfg.payload.as_deref() {
        Some(dir) => match payload_release(cfg, &layout, dir, &mut trust) {
            Ok(r) => {
                layout.log(&format!(
                    "offline payload {}: installing {} build {} ({})",
                    dir.display(),
                    r.manifest.product.as_str(),
                    r.manifest.build_seq,
                    r.manifest.version
                ));
                Some(r)
            }
            Err(e) => {
                layout.log(&format!("offline payload {} not used: {e:#}", dir.display()));
                None
            }
        },
        None => None,
    };
    // One mirror health for the whole update: a primary that failed for
    // keys / pointer / manifest is skipped by the blobs while it cools down
    // (and probed again after), instead of every step paying its ladder.
    let health = operation_health(cfg, &layout);
    let release = match from_payload {
        Some(r) => r,
        None => fetch_verified(cfg, &layout, transport, progress, &mut trust, &health)?,
    };
    let mut opts = cfg.install_options();
    opts.download.health = Some(health);
    let report = install(
        &layout,
        transport,
        &release,
        &trust,
        &opts,
        progress,
    )?;
    Ok((release, report))
}

/// "验证并修复": verify the current version; repair from the CDN if asked.
pub fn verify(
    cfg: &Config,
    transport: Option<&dyn Transport>,
    progress: &Progress,
) -> Result<RepairReport> {
    let layout = cfg.layout();
    let tiers = small_file_tiers(cfg, &layout);
    let repair = transport.map(|t| (t, &tiers));
    verify_and_repair(&layout, repair, &cfg.install_options(), progress)
}
