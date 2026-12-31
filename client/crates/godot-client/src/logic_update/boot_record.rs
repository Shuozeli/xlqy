//! `files/logic/state/boot.cfg`: which installed logic version
//! `scripts/Boot.gd` loads on the next start, in Godot's `ConfigFile` format.
//!
//! ```text
//! [logic]
//! seq=12
//! fallback=11
//! bad=[13]
//! attempts=0
//! ```
//!
//! Boot.gd counts a start in `attempts` before it loads `seq`; the logic
//! resets it once the login screen is up. After [`MAX_ATTEMPTS`] starts that
//! never got there, or when the version fails to load, Boot.gd moves `seq`
//! to `bad` and falls back. A bad version is never activated again.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Starts of one version that may fail before Boot.gd gives up on it.
pub const MAX_ATTEMPTS: u32 = 2;

/// The update thread and the main thread both change the record.
static WRITE_LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BootRecord {
    /// Installed version to load (`versions/<seq>`); 0 = the APK's logic.
    pub seq: u64,
    /// Version to use when `seq` fails; 0 = the APK's logic.
    pub fallback: u64,
    /// Versions that failed to boot.
    pub bad: Vec<u64>,
    /// Starts of `seq` that have not reached the login screen yet.
    pub attempts: u32,
}

impl BootRecord {
    pub fn path(root: &Path) -> PathBuf {
        root.join("state").join("boot.cfg")
    }

    /// The saved record; missing or unreadable means the APK's logic.
    pub fn load(root: &Path) -> Self {
        std::fs::read_to_string(Self::path(root))
            .map(|text| Self::parse(&text))
            .unwrap_or_default()
    }

    /// Write atomically (temp file + rename) so Boot.gd never reads half.
    pub fn save(&self, root: &Path) -> std::io::Result<()> {
        let path = Self::path(root);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("cfg.tmp");
        std::fs::write(&tmp, self.encode())?;
        std::fs::rename(tmp, path)
    }

    /// Load, change and save as one step, so the update thread and the main
    /// thread never overwrite each other's change. Saves only on a change.
    pub fn update<T>(root: &Path, change: impl FnOnce(&mut Self) -> T) -> std::io::Result<T> {
        let _guard = WRITE_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let mut record = Self::load(root);
        let before = record.clone();
        let out = change(&mut record);
        if record != before {
            record.save(root)?;
        }
        Ok(out)
    }

    pub fn encode(&self) -> String {
        let bad = self
            .bad
            .iter()
            .map(u64::to_string)
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            "[logic]\nseq={}\nfallback={}\nbad=[{bad}]\nattempts={}\n",
            self.seq, self.fallback, self.attempts
        )
    }

    /// Lenient: unknown keys and malformed values are ignored.
    pub fn parse(text: &str) -> Self {
        let mut record = Self::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            match key.trim() {
                "seq" => record.seq = value.parse().unwrap_or(0),
                "fallback" => record.fallback = value.parse().unwrap_or(0),
                "attempts" => record.attempts = value.parse().unwrap_or(0),
                "bad" => {
                    record.bad = value
                        .trim_start_matches('[')
                        .trim_end_matches(']')
                        .split(',')
                        .filter_map(|v| v.trim().parse().ok())
                        .collect();
                }
                _ => {}
            }
        }
        record
    }

    pub fn is_bad(&self, seq: u64) -> bool {
        self.bad.contains(&seq)
    }

    /// Load `seq` from the next start on; the version loaded now becomes the
    /// fallback (unless it is the APK's logic or bad).
    pub fn activate(&mut self, seq: u64) {
        if self.seq == seq {
            return;
        }
        if self.seq != 0 && !self.is_bad(self.seq) {
            self.fallback = self.seq;
        }
        self.seq = seq;
        self.attempts = 0;
    }

    /// The fallback must be newer than the logic inside the APK: an older one
    /// was left by the app this APK replaced, maybe for other assets.
    pub fn forget_fallback_before(&mut self, apk_seq: u64) {
        if self.fallback <= apk_seq {
            self.fallback = 0;
        }
    }

    /// The running logic reached the login screen: the version is good.
    pub fn boot_ok(&mut self) -> bool {
        let changed = self.attempts != 0;
        self.attempts = 0;
        changed
    }
}
