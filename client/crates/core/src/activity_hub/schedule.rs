//! 活动日历 rows projected from the server's calendar
//! (`S2cWelfareStatus::calendar`, built from `rewards::schedule` and the
//! operations calendar). The client keeps no copy of the timetable, so it
//! can never list an event the server does not run or miss one it does.

use crate::welfare::WelfareCalendarEvent;

/// Live window state of one timed activity relative to the clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalendarStatus {
    Running,
    Upcoming,
    Ended,
    /// Runs on another weekday (in practice the Sunday events).
    SundayOnly,
}

impl CalendarStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Running => crate::tr!("进行中"),
            Self::Upcoming => crate::tr!("稍后开启"),
            Self::Ended => crate::tr!("已结束"),
            Self::SundayOnly => crate::tr!("周日开放"),
        }
    }
}

/// One projected row of the 活动日历 timeline.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarEntry {
    pub name: String,
    pub place: String,
    /// `HH:MM-HH:MM`, or 全天开放.
    pub hours: String,
    pub sunday_only: bool,
    pub status: CalendarStatus,
}

fn hours(row: &WelfareCalendarEvent) -> String {
    if row.all_day {
        return crate::tr!("全天开放").to_owned();
    }
    format!(
        "{:02}:{:02}-{:02}:{:02}",
        row.start_minute / 60,
        row.start_minute % 60,
        row.end_minute / 60,
        row.end_minute % 60
    )
}

/// The calendar `rows` at server `weekday` (1..7 = Monday..Sunday) and
/// `minute` of the day.
pub fn calendar_entries(
    rows: &[WelfareCalendarEvent],
    weekday: u8,
    minute: u16,
) -> Vec<CalendarEntry> {
    rows.iter()
        .map(|row| {
            let other_day = row.weekday != 0 && row.weekday != weekday;
            let status = if other_day {
                CalendarStatus::SundayOnly
            } else if row.all_day || (row.start_minute <= minute && minute < row.end_minute) {
                CalendarStatus::Running
            } else if minute < row.start_minute {
                CalendarStatus::Upcoming
            } else {
                CalendarStatus::Ended
            };
            CalendarEntry {
                name: row.name.clone(),
                place: row.place.clone(),
                hours: hours(row),
                sunday_only: row.weekday == 7,
                status,
            }
        })
        .collect()
}
