//! The launcher configuration for this app's logic root.

use std::path::{Path, PathBuf};

use xlqy_dist_core::model::{Platform, Product};
use xlqy_launcher_core::download::DownloadOptions;
use xlqy_launcher_core::ops::Config;
use xlqy_launcher_core::remote::{RetryPolicy, DEFAULT_BASE_URL};
use xlqy_launcher_core::{mirrors, roots};

/// Logic bundles have their own channel: desktop launchers reject a channel
/// pointer that names a platform they do not know.
pub const CHANNEL: &str = "android";

/// Facts the APK stamps into `xlqy-update.cfg` (`mobile/scripts/pack-apk.mjs`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ApkInfo {
    /// The APK shell build: Boot.gd, the Godot engine and the assets. A
    /// bundle names the oldest shell it runs on (`min_launcher_build_seq`).
    pub shell: u64,
    /// The dist build of the logic shipped inside the APK.
    pub logic_seq: u64,
}

impl ApkInfo {
    pub fn parse(cfg: &str) -> Self {
        let mut info = Self::default();
        for line in cfg.lines() {
            match line.split_once('=') {
                Some(("shell", v)) => info.shell = v.trim().parse().unwrap_or(0),
                Some(("logic_seq", v)) => info.logic_seq = v.trim().parse().unwrap_or(0),
                _ => {}
            }
        }
        info
    }
}

/// This device's bundle platform; `None` off Android (the desktop peer).
pub fn platform() -> Option<Platform> {
    if !cfg!(target_os = "android") {
        None
    } else if cfg!(target_arch = "aarch64") {
        Some(Platform::AndroidArm64)
    } else if cfg!(target_arch = "x86_64") {
        Some(Platform::AndroidX86_64)
    } else {
        None
    }
}

pub fn logic_root(files_dir: &Path) -> PathBuf {
    files_dir.join("logic")
}

/// Fails when the build embeds no root keys (`XLQY_LAUNCHER_ROOT_KEYS`):
/// such a build never installs anything.
pub fn config(files_dir: &Path, apk: ApkInfo, platform: Platform) -> anyhow::Result<Config> {
    let base_urls = vec![DEFAULT_BASE_URL.to_owned()];
    Ok(Config {
        root: logic_root(files_dir),
        backup_urls: mirrors::builtin_backups(&base_urls),
        base_urls,
        channel: CHANNEL.to_owned(),
        product: Product::Game,
        platform,
        download: DownloadOptions::default(),
        fetch: RetryPolicy::default(),
        threads: 2,
        roots: roots::embedded_roots()?,
        launcher_build_seq: apk.shell,
        payload: None,
    })
}
