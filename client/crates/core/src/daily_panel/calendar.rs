//! The 日历 tab: a Monday..Sunday strip and the picked day's time slots,
//! built from the server's 活动日历 rows (`S2cWelfareStatus::calendar`) and
//! its clock. Rows with the same hours share one slot; all-day rows come
//! first. The next event to start (today, else the nearest later day) is
//! marked so the player sees at once what comes next.

use crate::welfare::WelfareCalendarEvent;

const DAY_MINUTES: u32 = 24 * 60;

/// One day block of the strip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DayChip {
    /// 1..7 = Monday..Sunday.
    pub weekday: u8,
    pub label: &'static str,
    /// Timed and all-day events that run that day.
    pub events: usize,
    pub today: bool,
    pub selected: bool,
}

/// Where a slot of today stands at the server clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotStatus {
    Running,
    /// The next slot to start (one per calendar).
    Next,
    Later,
    Ended,
    /// A slot of another day.
    OtherDay,
}

impl SlotStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Running => crate::tr!("进行中"),
            Self::Next => crate::tr!("下一场"),
            Self::Later => crate::tr!("稍后"),
            Self::Ended => crate::tr!("已结束"),
            Self::OtherDay => "",
        }
    }
}

/// Events sharing one time window on the picked day.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarSlot {
    /// `HH:MM-HH:MM`, or 全天.
    pub hours: String,
    pub names: Vec<String>,
    pub places: Vec<String>,
    pub all_day: bool,
    /// Runs on this weekday only (in practice the Sunday events).
    pub weekly: bool,
    pub status: SlotStatus,
}

/// The whole 日历 tab.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WeekCalendar {
    pub loaded: bool,
    pub days: Vec<DayChip>,
    /// The picked day (1..7).
    pub day: u8,
    pub slots: Vec<CalendarSlot>,
    /// The banner: what runs now, or the next event and how long until it.
    pub banner: String,
}

/// Short weekday name, 1..7 = 周一..周日.
pub fn day_label(weekday: u8) -> &'static str {
    match weekday {
        1 => crate::tr!("周一"),
        2 => crate::tr!("周二"),
        3 => crate::tr!("周三"),
        4 => crate::tr!("周四"),
        5 => crate::tr!("周五"),
        6 => crate::tr!("周六"),
        _ => crate::tr!("周日"),
    }
}

fn runs_on(row: &WelfareCalendarEvent, weekday: u8) -> bool {
    row.weekday == 0 || row.weekday == weekday
}

fn hhmm(minute: u16) -> String {
    format!("{:02}:{:02}", minute / 60, minute % 60)
}

fn hours(row: &WelfareCalendarEvent) -> String {
    if row.all_day {
        crate::tr!("全天").to_owned()
    } else {
        format!("{}-{}", hhmm(row.start_minute), hhmm(row.end_minute))
    }
}

/// The next timed start after `(weekday, minute)`, as (weekday, start
/// minute, minutes until it). Searches today after `minute`, then the
/// following seven days.
pub fn next_start(rows: &[WelfareCalendarEvent], weekday: u8, minute: u16) -> Option<(u8, u16, u32)> {
    (0..=7u32).find_map(|ahead| {
        let day = ((u32::from(weekday) - 1 + ahead) % 7 + 1) as u8;
        rows.iter()
            .filter(|row| !row.all_day && runs_on(row, day))
            .filter(|row| ahead > 0 || row.start_minute > minute)
            .map(|row| row.start_minute)
            .min()
            .map(|start| {
                let until = ahead * DAY_MINUTES + u32::from(start) - u32::from(minute);
                (day, start, until)
            })
    })
}

fn wait_text(minutes: u32) -> String {
    let (hours, minutes) = (minutes / 60, minutes % 60);
    match (hours, minutes) {
        (0, m) => crate::tr!("{}分钟", m),
        (h, 0) => crate::tr!("{}小时", h),
        (h, m) => crate::tr!("{}小时{}分", h, m),
    }
}

/// The 日历 tab for server `weekday` (1..7) at `minute` of the day, with
/// `picked` (1..7, 0 = today) selected.
pub fn week_calendar(rows: &[WelfareCalendarEvent], weekday: u8, minute: u16, picked: u8) -> WeekCalendar {
    if rows.is_empty() || !(1..=7).contains(&weekday) {
        return WeekCalendar::default();
    }
    let day = if (1..=7).contains(&picked) { picked } else { weekday };
    let days = (1..=7u8)
        .map(|d| DayChip {
            weekday: d,
            label: day_label(d),
            events: rows.iter().filter(|row| runs_on(row, d)).count(),
            today: d == weekday,
            selected: d == day,
        })
        .collect();
    let next = next_start(rows, weekday, minute);

    let mut on_day: Vec<&WelfareCalendarEvent> = rows.iter().filter(|row| runs_on(row, day)).collect();
    on_day.sort_by_key(|row| (!row.all_day, row.start_minute, row.end_minute));
    let mut slots: Vec<CalendarSlot> = Vec::new();
    for row in on_day {
        let status = if day != weekday {
            SlotStatus::OtherDay
        } else if row.all_day || (row.start_minute <= minute && minute < row.end_minute) {
            SlotStatus::Running
        } else if minute >= row.end_minute {
            SlotStatus::Ended
        } else if next.is_some_and(|(d, start, _)| d == day && start == row.start_minute) {
            SlotStatus::Next
        } else {
            SlotStatus::Later
        };
        let hours = hours(row);
        match slots.last_mut() {
            Some(slot) if slot.hours == hours && slot.all_day == row.all_day => {
                slot.names.push(row.name.clone());
                if !slot.places.contains(&row.place) {
                    slot.places.push(row.place.clone());
                }
                slot.weekly |= row.weekday != 0;
            }
            _ => slots.push(CalendarSlot {
                hours,
                names: vec![row.name.clone()],
                places: vec![row.place.clone()],
                all_day: row.all_day,
                weekly: row.weekday != 0,
                status,
            }),
        }
    }

    let running: Vec<&str> = rows
        .iter()
        .filter(|row| !row.all_day && runs_on(row, weekday))
        .filter(|row| row.start_minute <= minute && minute < row.end_minute)
        .map(|row| row.name.as_str())
        .collect();
    let banner = if !running.is_empty() {
        crate::tr!("正在进行：{}", running.join("、"))
    } else if let Some((d, start, until)) = next {
        let names: Vec<&str> = rows
            .iter()
            .filter(|row| !row.all_day && runs_on(row, d) && row.start_minute == start)
            .map(|row| row.name.as_str())
            .collect();
        let when = if d == weekday { crate::tr!("今天").to_owned() } else { day_label(d).to_owned() };
        crate::tr!("下一场：{} {} {}（还有{}）", when, hhmm(start), names.join("、"), wait_text(until))
    } else {
        String::new()
    };
    WeekCalendar {
        loaded: true,
        days,
        day,
        slots,
        banner,
    }
}
