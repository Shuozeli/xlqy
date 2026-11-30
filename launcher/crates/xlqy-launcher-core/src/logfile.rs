//! The user's launcher log: one rotating text file per user, for support.
//!
//! * macOS: `~/Library/Logs/XLQY Launcher/launcher.log`
//! * Windows: `%LOCALAPPDATA%\XLQY\logs\launcher.log`
//! * `XLQY_LAUNCHER_LOG_DIR=<dir>` overrides; under `XLQY_INSTALL_BASE`
//!   (tests) it is `<base>/Logs`.
//!
//! Lines: `<UTC time> [pid] <text>`: phases, URLs, verification outcomes,
//! byte counts, errors. Never secrets: the launcher holds none (only public
//! root keys), and URLs carry no credentials. When the file passes
//! [`MAX_BYTES`] it becomes `launcher.log.1` (older: `.2`, `.3`; the oldest is
//! dropped). Logging is best effort and never fails an operation.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

pub const ENV: &str = "XLQY_LAUNCHER_LOG_DIR";
pub const MAX_BYTES: u64 = 4 * 1024 * 1024;
pub const KEEP: usize = 3;

static LOCK: Mutex<()> = Mutex::new(());

pub fn log_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os(ENV).filter(|v| !v.is_empty()) {
        return PathBuf::from(dir);
    }
    if let Some(base) = std::env::var_os(crate::paths::OVERRIDE_ENV).filter(|v| !v.is_empty()) {
        return PathBuf::from(base).join("Logs");
    }
    if cfg!(windows) {
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
        local.join("XLQY").join("logs")
    } else {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
        home.join("Library/Logs/XLQY Launcher")
    }
}

pub fn log_file() -> PathBuf {
    log_dir().join("launcher.log")
}

/// `YYYY-MM-DD HH:MM:SSZ` for Unix seconds (civil-from-days, UTC).
pub fn utc(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}Z",
        rem / 3600,
        rem / 60 % 60,
        rem % 60
    )
}

fn rotate(path: &std::path::Path) {
    let name = |n: usize| path.with_extension(format!("log.{n}"));
    let _ = fs::remove_file(name(KEEP));
    for n in (1..KEEP).rev() {
        let _ = fs::rename(name(n), name(n + 1));
    }
    let _ = fs::rename(path, name(1));
}

/// Append one line (best effort).
pub fn write(text: &str) {
    let _guard = LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let path = log_file();
    if fs::create_dir_all(log_dir()).is_err() {
        return;
    }
    if fs::metadata(&path).is_ok_and(|m| m.len() >= MAX_BYTES) {
        rotate(&path);
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        let line = text.replace(['\r', '\n'], " ");
        let _ = writeln!(f, "{} [{}] {line}", utc(crate::now_unix()), std::process::id());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_formats_known_instants() {
        // Arrange
        let instants = [0u64, 1_763_300_000, 951_782_400];

        // Act
        let text: Vec<String> = instants.iter().map(|&s| utc(s)).collect();

        // Assert
        assert_eq!(text, ["1970-01-01 00:00:00Z", "2025-11-16 13:33:20Z", "2000-02-29 00:00:00Z"]);
    }

    #[test]
    fn full_log_rotates_and_keeps_three_old_files() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("launcher.log");
        for n in 1..=KEEP {
            fs::write(path.with_extension(format!("log.{n}")), format!("old{n}")).unwrap();
        }
        fs::write(&path, "current").unwrap();

        // Act
        rotate(&path);

        // Assert
        assert!(!path.exists());
        assert_eq!(fs::read_to_string(path.with_extension("log.1")).unwrap(), "current");
        assert_eq!(fs::read_to_string(path.with_extension("log.3")).unwrap(), "old2");
        assert!(!path.with_extension("log.4").exists());
    }
}
