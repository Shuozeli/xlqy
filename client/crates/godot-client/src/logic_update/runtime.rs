//! One process owns the Android update configuration. Each attempt gets a
//! fresh progress tracker and transport, but reuses verified files on disk.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use xlqy_dist_core::model::Platform;
use xlqy_launcher_core::transport::DefaultTransport;

use super::boot_record::BootRecord;
use super::config::{self, ApkInfo};
use super::worker::{run_with, Phase, Shared, UpdateView};

static UPDATER: OnceLock<Updater> = OnceLock::new();
static RUNNING_SEQ: AtomicU64 = AtomicU64::new(0);

struct Updater {
    files_dir: PathBuf,
    apk: ApkInfo,
    platform: Platform,
    attempts: Attempts,
}

#[derive(Default)]
pub(super) struct Attempts(Mutex<Option<Arc<Shared>>>);

impl Attempts {
    /// Reserve the attempt before spawning. A completed installation must
    /// restart before another update can change the boot record.
    pub(super) fn begin(&self) -> Option<Arc<Shared>> {
        let mut current = self.0.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(active) = current.as_ref() {
            if matches!(
                active.snapshot().phase,
                Phase::Checking | Phase::Downloading | Phase::Ready
            ) {
                return None;
            }
        }
        let next = Arc::new(Shared::new());
        *current = Some(Arc::clone(&next));
        Some(next)
    }

    pub(super) fn view(&self) -> UpdateView {
        let current = self.0.lock().unwrap_or_else(|p| p.into_inner());
        current.as_ref().map(|a| a.view()).unwrap_or_default()
    }
}

impl Updater {
    fn launch(&'static self) -> bool {
        let Some(attempt) = self.attempts.begin() else {
            return false;
        };
        let task = Arc::clone(&attempt);
        let spawned = std::thread::Builder::new()
            .name("xlqy-logic-update".into())
            .spawn(move || {
                let outcome = config::config(&self.files_dir, self.apk, self.platform)
                    .and_then(|cfg| run_with(&task, &cfg, &DefaultTransport::new(), running_seq()));
                task.finish(outcome);
            });
        if spawned.is_err() {
            attempt.fail_to_start();
        }
        true
    }
}

pub fn running_seq() -> u64 {
    RUNNING_SEQ.load(Ordering::Relaxed)
}

/// `boot_seq` is the logic loaded by Boot.gd, or zero for the bundled logic.
pub fn start(files_dir: Option<&Path>, apk_cfg: &str, boot_seq: u64) {
    let apk = ApkInfo::parse(apk_cfg);
    RUNNING_SEQ.store(
        if boot_seq > 0 {
            boot_seq
        } else {
            apk.logic_seq
        },
        Ordering::Relaxed,
    );
    let (Some(files_dir), Some(platform)) = (files_dir, config::platform()) else {
        return;
    };
    let root = config::logic_root(files_dir);
    std::env::set_var(xlqy_launcher_core::logfile::ENV, root.join("logs"));
    let _ = BootRecord::update(&root, |record| record.forget_fallback_before(apk.logic_seq));
    let updater = Updater {
        files_dir: files_dir.to_owned(),
        apk,
        platform,
        attempts: Attempts::default(),
    };
    if UPDATER.set(updater).is_ok() {
        retry();
    }
}

/// Return false for a duplicate tap. Hosts without the Android updater can
/// still recheck their protocol with the server.
pub fn retry() -> bool {
    UPDATER.get().is_none_or(Updater::launch)
}

pub fn view() -> UpdateView {
    UPDATER.get().map(|u| u.attempts.view()).unwrap_or_default()
}

pub fn mark_boot_ok() {
    if let Some(updater) = UPDATER.get() {
        let root = config::logic_root(&updater.files_dir);
        let _ = BootRecord::update(&root, |record| record.boot_ok());
    }
}
