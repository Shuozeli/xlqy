//! Why the last run ended (`android.app.ApplicationExitInfo`, Android 11 on).

use super::disk::Mark;
use super::event::Report;

pub(super) struct Told {
    pub reason: i32,
    /// Unix seconds.
    pub ended_at: i64,
    pub memory_kb: i64,
}

/// `None`: the player, or an update, ended it.
pub(super) fn report(mark: &Mark, told: &Told) -> Option<Report> {
    let minutes = (told.ended_at - mark.started as i64) / 60;
    // Android's last word may be about a run before the one that left the mark.
    let known = told.reason != 0 && minutes >= 0;
    let (kind, why) = match told.reason {
        _ if !known => ("cut", "closed hard, for a reason Android does not tell".to_owned()),
        // EXIT_SELF, PERMISSION_CHANGE, USER_REQUESTED, USER_STOPPED, PACKAGE_*.
        1 | 8 | 10 | 11 | 15 | 16 => return None,
        3 => ("memory", "closed by Android: out of memory".to_owned()),
        4 => ("crash", "closed by a crash in Java".to_owned()),
        5 => ("crash", "closed by a native crash".to_owned()),
        6 => ("hang", "closed by Android: the game did not answer".to_owned()),
        other => ("cut", format!("closed hard: Android's reason {other}")),
    };
    let mut report = Report::new(kind, why);
    report.level = "fatal";
    report.release = Some((mark.release.clone(), mark.logic));
    if known {
        report.at = told.ended_at as f64;
        report.extra.push(("minutes_until_the_end", minutes));
        report.extra.push(("memory_at_the_end_mb", told.memory_kb / 1024));
    }
    Some(report)
}
