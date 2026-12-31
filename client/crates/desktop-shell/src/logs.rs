//! The persistent log (desktop/electron/logs.js): shell lines, the client's
//! own output and the game server's, 5 MB a file, 5 files kept. Logging
//! never stops the game.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::{Environment, Platform};

const MAX_BYTES: u64 = 5 * 1024 * 1024;
const KEPT_FILES: usize = 5;

/// `XLQY_LOG_DIR`, else the system's log place for `name`, else `fallback`.
pub fn log_directory(
    platform: Platform,
    environment: &Environment,
    name: &str,
    user_data: &Path,
) -> PathBuf {
    if let Some(explicit) = environment.path("XLQY_LOG_DIR") {
        return explicit.into();
    }
    let usual = match platform {
        Platform::Windows => environment
            .path("LOCALAPPDATA")
            .map(|local| PathBuf::from(local).join(name).join("logs")),
        Platform::MacOs => environment
            .path("HOME")
            .map(|home| PathBuf::from(home).join("Library/Logs").join(name)),
        Platform::Other => None,
    };
    usual.unwrap_or_else(|| user_data.join("logs"))
}

struct Open {
    file: File,
    size: u64,
}

pub struct RotatingLog {
    path: PathBuf,
    max_bytes: u64,
    open: Mutex<Option<Open>>,
}

impl RotatingLog {
    pub fn new(directory: &Path, name: &str) -> Self {
        Self::with_limit(directory, name, MAX_BYTES)
    }

    fn with_limit(directory: &Path, name: &str, max_bytes: u64) -> Self {
        let path = directory.join(name);
        let _ = std::fs::create_dir_all(directory);
        let open = Mutex::new(open(&path));
        Self {
            path,
            max_bytes,
            open,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Append one line with its UTC time, without terminal colours.
    pub fn write(&self, line: &str) {
        let line = format!(
            "{} {}\n",
            timestamp(SystemTime::now()),
            without_colours(line)
        );
        let mut slot = self
            .open
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let full = slot
            .as_ref()
            .is_some_and(|open| open.size > 0 && open.size + line.len() as u64 > self.max_bytes);
        if full {
            *slot = None;
            self.rotate();
            *slot = open(&self.path);
        }
        if let Some(open) = slot.as_mut() {
            if open.file.write_all(line.as_bytes()).is_ok() {
                open.size += line.len() as u64;
            }
        }
    }

    fn rotate(&self) {
        let numbered = |index: usize| {
            let mut name = self.path.as_os_str().to_owned();
            name.push(format!(".{index}"));
            PathBuf::from(name)
        };
        let _ = std::fs::remove_file(numbered(KEPT_FILES - 1));
        for index in (1..KEPT_FILES - 1).rev() {
            let _ = std::fs::rename(numbered(index), numbered(index + 1));
        }
        let _ = std::fs::rename(&self.path, numbered(1));
    }
}

fn open(path: &Path) -> Option<Open> {
    let file = OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)
        .ok()?;
    let size = file.metadata().ok()?.len();
    Some(Open { file, size })
}

fn without_colours(line: &str) -> String {
    let mut plain = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(start) = rest.find("\x1b[") {
        plain.push_str(&rest[..start]);
        let code = &rest[start + 2..];
        match code.find(|character: char| character.is_ascii_alphabetic()) {
            Some(end) => rest = &code[end + 1..],
            None => return plain,
        }
    }
    plain.push_str(rest);
    plain
}

/// `2026-12-17T05:20:00.123Z`.
fn timestamp(now: SystemTime) -> String {
    let since = now.duration_since(UNIX_EPOCH).unwrap_or_default();
    let seconds = since.as_secs() as i64;
    let (year, month, day) = civil_date(seconds.div_euclid(86_400));
    let time = seconds.rem_euclid(86_400);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        time / 3_600,
        time % 3_600 / 60,
        time % 60,
        since.subsec_millis()
    )
}

/// Howard Hinnant's `civil_from_days`.
fn civil_date(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::tests::TemporaryDirectory;
    use std::time::Duration;

    #[test]
    fn lines_are_stamped_and_lose_their_colours() {
        // Arrange
        let directory = TemporaryDirectory::new("log-lines");
        let log = RotatingLog::new(directory.path(), "xlqy.log");

        // Act
        log.write("\x1b[32mINFO\x1b[0m 仙侣奇缘");

        // Assert
        let text = std::fs::read_to_string(log.path()).unwrap();
        assert!(text.ends_with("Z INFO 仙侣奇缘\n"), "{text:?}");
    }

    #[test]
    fn a_full_log_rotates_and_keeps_five_files() {
        // Arrange
        let directory = TemporaryDirectory::new("log-rotate");
        let log = RotatingLog::with_limit(directory.path(), "xlqy.log", 60);

        // Act
        for index in 0..20 {
            log.write(&format!("line {index} with some length"));
        }

        // Assert
        let files = std::fs::read_dir(directory.path()).unwrap().count();
        let newest = std::fs::read_to_string(log.path()).unwrap();
        assert_eq!(files, KEPT_FILES);
        assert!(newest.contains("line 19"));
    }

    #[test]
    fn the_time_is_iso_8601_utc() {
        // Arrange
        let moment = UNIX_EPOCH + Duration::from_millis(1_797_484_800_007);

        // Act
        let text = timestamp(moment);

        // Assert
        assert_eq!(text, "2026-12-17T05:20:00.007Z");
    }
}
