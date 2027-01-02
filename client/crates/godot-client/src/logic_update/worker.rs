//! The background update: check the `android` channel, install a newer
//! logic version with the launcher's installer, and point the boot record at
//! it so `scripts/Boot.gd` loads it on the next start.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use xlqy_launcher_core::error::{kind_of, Kind};
use xlqy_launcher_core::layout::Layout;
use xlqy_launcher_core::ops::{self, Config};
use xlqy_launcher_core::progress::Progress;
use xlqy_launcher_core::running::LauncherLock;
use xlqy_launcher_core::state;
use xlqy_launcher_core::transport::{DefaultTransport, Transport};

use super::boot_record::BootRecord;
use super::config::{self, ApkInfo};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    /// No updater on this build (not Android, or no root keys).
    #[default]
    Off,
    Checking,
    Downloading,
    /// The running logic is the newest the channel offers.
    Latest,
    /// A newer version is installed: restart to load it.
    Ready,
    /// The newest version needs a newer APK.
    ApkTooOld,
    /// Offline or a mirror failed; play continues on the running logic.
    Failed,
}

impl Phase {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Checking => "checking",
            Self::Downloading => "downloading",
            Self::Latest => "latest",
            Self::Ready => "ready",
            Self::ApkTooOld => "apk_too_old",
            Self::Failed => "failed",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpdateView {
    pub phase: Phase,
    /// Download progress while `Downloading`, 0–100.
    pub percent: u8,
    /// The version installing or installed for the next start.
    pub target_seq: u64,
    pub error: String,
}

pub(super) struct Shared {
    root: PathBuf,
    progress: Progress,
    view: Mutex<UpdateView>,
}

impl Shared {
    pub(super) fn new(root: PathBuf) -> Self {
        Self {
            root,
            progress: Progress::default(),
            view: Mutex::new(UpdateView {
                phase: Phase::Checking,
                ..UpdateView::default()
            }),
        }
    }

    pub(super) fn snapshot(&self) -> UpdateView {
        self.view.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    /// Record how the run ended.
    pub(super) fn finish(&self, outcome: anyhow::Result<Phase>) {
        self.update(|view| match outcome {
            Ok(phase) => view.phase = phase,
            Err(e) if kind_of(&e) == Kind::LauncherTooOld => view.phase = Phase::ApkTooOld,
            Err(e) => {
                view.phase = Phase::Failed;
                view.error = format!("{e:#}");
            }
        });
    }

    fn update(&self, change: impl FnOnce(&mut UpdateView)) {
        change(&mut self.view.lock().unwrap_or_else(|p| p.into_inner()));
    }
}

struct RetryContext {
    files_dir: PathBuf,
    apk: ApkInfo,
    running: u64,
}

static SHARED: OnceLock<Arc<Shared>> = OnceLock::new();
static RETRY_CTX: OnceLock<RetryContext> = OnceLock::new();
static RUNNING_SEQ: AtomicU64 = AtomicU64::new(0);

/// What to do about the channel's newest version `target`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Plan {
    UpToDate,
    /// Installed already (e.g. before a restart that never happened).
    Activate(u64),
    Install(u64),
}

pub(super) fn plan(running: u64, target: u64, installed: Option<u64>, record: &BootRecord) -> Plan {
    if target <= running || record.is_bad(target) {
        Plan::UpToDate
    } else if installed == Some(target) {
        Plan::Activate(target)
    } else {
        Plan::Install(target)
    }
}

/// The logic version running now: what Boot.gd loaded (`boot_seq`), else
/// the APK's own.
pub fn running_seq() -> u64 {
    RUNNING_SEQ.load(Ordering::Relaxed)
}

/// Start the one background check of this process. `boot_seq` is the
/// version Boot.gd loaded (0 = the APK's logic).
pub fn start(files_dir: Option<&Path>, apk_cfg: &str, boot_seq: u64) {
    let apk = ApkInfo::parse(apk_cfg);
    let running = if boot_seq > 0 {
        boot_seq
    } else {
        apk.logic_seq
    };
    RUNNING_SEQ.store(running, Ordering::Relaxed);
    let (Some(files_dir), Some(platform)) = (files_dir, config::platform()) else {
        return;
    };
    let root = config::logic_root(files_dir);
    std::env::set_var(xlqy_launcher_core::logfile::ENV, root.join("logs"));
    let _ = BootRecord::update(&root, |record| record.forget_fallback_before(apk.logic_seq));
    let shared = Arc::new(Shared::new(root));
    if SHARED.set(Arc::clone(&shared)).is_err() {
        return;
    }
    let _ = RETRY_CTX.set(RetryContext {
        files_dir: files_dir.to_path_buf(),
        apk: apk.clone(),
        running,
    });
    let files_dir = files_dir.to_path_buf();
    let spawned = std::thread::Builder::new()
        .name("xlqy-logic-update".into())
        .spawn(move || {
            let outcome = config::config(&files_dir, apk, platform)
                .and_then(|cfg| run_with(&shared, &cfg, &DefaultTransport::new(), running));
            shared.finish(outcome);
        });
    if spawned.is_err() {
        if let Some(shared) = SHARED.get() {
            shared.update(|view| view.phase = Phase::Failed);
        }
    }
}

/// Retry one logic update pull when the previous attempt ended in `Phase::Failed`
/// (e.g. user tapped "重新检测" after a transient network glitch).
pub fn retry_if_failed() -> bool {
    let (Some(shared), Some(ctx), Some(platform)) =
        (SHARED.get(), RETRY_CTX.get(), config::platform())
    else {
        return false;
    };
    let should_retry = {
        let mut view = shared.view.lock().unwrap_or_else(|p| p.into_inner());
        if view.phase != Phase::Failed {
            false
        } else {
            view.phase = Phase::Checking;
            view.percent = 0;
            view.error.clear();
            true
        }
    };
    if !should_retry {
        return false;
    }
    let shared_bg = Arc::clone(shared);
    let files_dir = ctx.files_dir.clone();
    let apk = ctx.apk;
    let running = ctx.running;
    let spawned = std::thread::Builder::new()
        .name("xlqy-logic-update-retry".into())
        .spawn(move || {
            let outcome = config::config(&files_dir, apk, platform)
                .and_then(|cfg| run_with(&shared_bg, &cfg, &DefaultTransport::new(), running));
            shared_bg.finish(outcome);
        });
    if spawned.is_err() {
        shared.update(|view| view.phase = Phase::Failed);
        return false;
    }
    true
}

/// One update check against `cfg`'s channel with `running` the version in
/// use now.
pub(super) fn run_with(
    shared: &Shared,
    cfg: &Config,
    transport: &dyn Transport,
    running: u64,
) -> anyhow::Result<Phase> {
    let record = BootRecord::load(&cfg.root);
    retire_bad_current(&cfg.root, &record)?;
    let quick = ops::check_pointer(cfg, transport, &shared.progress)?;
    let installed = quick.installed.as_ref().map(|i| i.build_seq);
    let seq = match plan(running, quick.pointer.entry.build_seq, installed, &record) {
        Plan::UpToDate => return Ok(Phase::Latest),
        Plan::Activate(seq) => seq,
        Plan::Install(seq) => {
            shared.update(|view| {
                view.phase = Phase::Downloading;
                view.target_seq = seq;
            });
            let (release, _) = ops::update(cfg, transport, &shared.progress)?;
            release.manifest.build_seq
        }
    };
    BootRecord::update(&cfg.root, |record| record.activate(seq))?;
    shared.update(|view| view.target_seq = seq);
    Ok(Phase::Ready)
}

/// After a rollback the installer's `current` is the version Boot marked bad
/// and the running one is its `previous`. An install keeps only the new
/// version and the one before it, so retire the bad one first: the running
/// version then stays as the fallback instead of being deleted.
fn retire_bad_current(root: &Path, record: &BootRecord) -> anyhow::Result<()> {
    let layout = Layout::new(root);
    let _lock = LauncherLock::acquire(&layout)?;
    let Some(mut st) = state::load(&layout.state_file())? else {
        return Ok(());
    };
    if !st
        .current
        .as_ref()
        .is_some_and(|c| record.is_bad(c.build_seq))
    {
        return Ok(());
    }
    st.current = st.previous.take().filter(|p| !record.is_bad(p.build_seq));
    state::save(&layout.state_file(), &st)?;
    Ok(())
}

/// The current state, with download progress.
pub fn view() -> UpdateView {
    let Some(shared) = SHARED.get() else {
        return UpdateView::default();
    };
    let mut view = shared.snapshot();
    if view.phase == Phase::Downloading {
        let snap = shared.progress.snapshot();
        if snap.total_bytes > 0 {
            view.percent = (snap.done_bytes.min(snap.total_bytes) * 100 / snap.total_bytes) as u8;
        }
    }
    view
}

/// The login screen is up: the running version booted fine.
pub fn mark_boot_ok() {
    let Some(shared) = SHARED.get() else {
        return;
    };
    let _ = BootRecord::update(&shared.root, |record| record.boot_ok());
}
