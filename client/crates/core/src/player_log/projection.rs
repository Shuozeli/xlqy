use super::{LogCategory, PlayerLogWindow, LOG_VISIBLE_ROWS};

/// The game's players and servers keep China Standard Time (UTC+8).
const LOG_UTC_OFFSET_SECS: i64 = 8 * 3_600;

/// One visible 日志 row: the server's line with its time and category.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerLogRow {
    pub seq: u64,
    /// `MM-DD HH:MM`.
    pub time: String,
    pub category: &'static str,
    pub text: String,
}

/// The 日志 window: the visible rows of the current filter, newest first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerLogView {
    pub filter: LogCategory,
    pub rows: Vec<PlayerLogRow>,
    /// First visible row and the loaded entry count (scroll bar).
    pub scroll: usize,
    pub total: usize,
    pub loading: bool,
    pub has_more: bool,
}

/// `(year, month, day)` of a day count since 1970-01-01 (proleptic
/// Gregorian, Howard Hinnant's `civil_from_days`).
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// `MM-DD HH:MM` of a Unix millisecond time in UTC+8.
pub fn log_time_text(at_unix_ms: u64) -> String {
    let secs = i64::try_from(at_unix_ms / 1_000).unwrap_or(i64::MAX / 2) + LOG_UTC_OFFSET_SECS;
    let (_, month, day) = civil(secs.div_euclid(86_400));
    let minute = secs.rem_euclid(86_400) / 60;
    format!("{month:02}-{day:02} {:02}:{:02}", minute / 60, minute % 60)
}

impl PlayerLogWindow {
    pub fn view(&self) -> PlayerLogView {
        let log = self.log();
        let rows = log
            .entries()
            .iter()
            .skip(self.scroll())
            .take(LOG_VISIBLE_ROWS)
            .map(|entry| PlayerLogRow {
                seq: entry.seq,
                time: log_time_text(entry.at_unix_ms),
                category: entry.category.label(),
                text: entry.text.clone(),
            })
            .collect();
        PlayerLogView {
            filter: log.filter(),
            rows,
            scroll: self.scroll(),
            total: log.entries().len(),
            loading: log.loading(),
            has_more: log.has_more(),
        }
    }
}
