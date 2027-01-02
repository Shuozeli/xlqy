//! The background update: check the `android` channel, install a newer
//! logic version with the launcher's installer, and point the boot record at
//! it so `scripts/Boot.gd` loads it on the next start.

use std::path::Path;
use std::sync::Mutex;

use xlqy_launcher_core::error::{kind_of, Kind};
use xlqy_launcher_core::layout::Layout;
use xlqy_launcher_core::ops::{self, Config};
use xlqy_launcher_core::progress::Progress;
use xlqy_launcher_core::running::LauncherLock;
use xlqy_launcher_core::state;
use xlqy_launcher_core::transport::Transport;

use super::boot_record::BootRecord;
use super::failure;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    /// No Android updater on this host.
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
    RolledBack,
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
            Self::RolledBack => "rolled_back",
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
    progress: Progress,
    view: Mutex<UpdateView>,
}

impl Shared {
    pub(super) fn new() -> Self {
        Self {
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
            Ok(Phase::RolledBack) => {
                view.phase = Phase::RolledBack;
                view.error =
                    "上次更新未能正常启动，已回退。请等待新版或用群里的完整安装包覆盖安装。".into();
            }
            Ok(phase) => view.phase = phase,
            Err(e) => {
                let kind = kind_of(&e);
                view.error = failure::message(kind, view.phase == Phase::Downloading).into();
                view.phase = if kind == Kind::LauncherTooOld {
                    Phase::ApkTooOld
                } else {
                    Phase::Failed
                };
            }
        });
    }

    pub(super) fn fail_to_start(&self) {
        self.update(|view| {
            view.phase = Phase::Failed;
            view.error = "无法启动更新任务，请关闭其他应用后重新检测。".into();
        });
    }

    pub(super) fn view(&self) -> UpdateView {
        let mut view = self.snapshot();
        if view.phase == Phase::Downloading {
            let snap = self.progress.snapshot();
            if snap.total_bytes > 0 {
                view.percent =
                    (snap.done_bytes.min(snap.total_bytes) * 100 / snap.total_bytes) as u8;
            }
        }
        view
    }

    fn update(&self, change: impl FnOnce(&mut UpdateView)) {
        change(&mut self.view.lock().unwrap_or_else(|p| p.into_inner()));
    }
}

/// What to do about the channel's newest version `target`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Plan {
    UpToDate,
    RolledBack,
    /// Installed already (e.g. before a restart that never happened).
    Activate(u64),
    Install(u64),
}

pub(super) fn plan(running: u64, target: u64, installed: Option<u64>, record: &BootRecord) -> Plan {
    if target <= running {
        Plan::UpToDate
    } else if record.is_bad(target) {
        Plan::RolledBack
    } else if installed == Some(target) {
        Plan::Activate(target)
    } else {
        Plan::Install(target)
    }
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
        Plan::RolledBack => return Ok(Phase::RolledBack),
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
