//! The timed-event calendar shown by the 活动大使 (今日日常, 活动日历) and
//! sent to clients inside `S2cWelfareStatus` (the 活动中心 活动日历 tab). It
//! mirrors the minute-script ports in `world/source_activity_minute` and the
//! siege/maze ports in `world.rs` (rules summary: `docs/gameplay-overview.md` §4.10);
//! it only describes them and never starts anything. The 知识竞赛 windows
//! (12:30, 19:30) were removed with the quiz on 2026-11-19, and 重阳登高
//! (no minute procedure spawns it) on 2026-11-22.
//!
//! Every row names the minute events (`operations::calendar`) it describes,
//! so the operations calendar decides what is listed: a row is shown while
//! one of its events is enabled and timed; the treasure caves flagged
//! `always_open` are listed once each as 全天开放 instead of their windows.
//! The windows are the ones the ported scripts pay in: the 试炼幻境 and 五行妖王
//! death scripts double experience in `CheckTime("12:00","13:00")` /
//! `("20:00","21:00")`, the 万邪岭 death script pays in 20:00-22:00.

use chrono::{Datelike, NaiveDate, NaiveTime, Timelike, Weekday};
use xlqy3_shared::welfare::CalendarEventStatus;

use crate::operations::calendar::{EventCalendar, MinuteEvent};

/// One window of a timed event, server local time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EventWindow {
    pub(crate) name: &'static str,
    pub(crate) place: &'static str,
    /// `None` every day; `Some(day)` only on that weekday.
    pub(crate) weekday: Option<Weekday>,
    pub(crate) start: (u32, u32),
    pub(crate) end: (u32, u32),
    /// The minute events this row describes.
    pub(crate) events: &'static [MinuteEvent],
}

const fn daily(
    name: &'static str,
    place: &'static str,
    start: (u32, u32),
    end: (u32, u32),
    events: &'static [MinuteEvent],
) -> EventWindow {
    EventWindow {
        name,
        place,
        weekday: None,
        start,
        end,
        events,
    }
}

const fn sunday(
    name: &'static str,
    place: &'static str,
    start: (u32, u32),
    end: (u32, u32),
    events: &'static [MinuteEvent],
) -> EventWindow {
    EventWindow {
        name,
        place,
        weekday: Some(Weekday::Sun),
        start,
        end,
        events,
    }
}

use MinuteEvent as E;

/// Timed rows, sorted by start time.
pub(crate) const EVENTS: [EventWindow; 21] = [
    daily(
        xlqy3_shared::tr!("小金猪·灵鼠"),
        xlqy3_shared::tr!("杭州城外"),
        (8, 0),
        (12, 0),
        &[E::JinZhu],
    ),
    sunday(
        xlqy3_shared::tr!("怪物攻城"),
        xlqy3_shared::tr!("杭州城"),
        (9, 0),
        (11, 0),
        &[E::MonsterSiege],
    ),
    sunday(
        xlqy3_shared::tr!("黄鹤楼地宫"),
        xlqy3_shared::tr!("黄鹤楼"),
        (10, 0),
        (16, 0),
        &[E::Maze],
    ),
    daily(
        xlqy3_shared::tr!("五毒虫王"),
        xlqy3_shared::tr!("仙霞岭、天目山、天台山"),
        (11, 0),
        (11, 55),
        &[E::WuDu],
    ),
    daily(
        xlqy3_shared::tr!("五行妖王"),
        xlqy3_shared::tr!("五行山山洞三"),
        (12, 0),
        (13, 0),
        &[E::WuXing],
    ),
    daily(
        xlqy3_shared::tr!("试炼幻境"),
        xlqy3_shared::tr!("试炼幻境"),
        (12, 0),
        (13, 0),
        &[E::Trial],
    ),
    daily(
        xlqy3_shared::tr!("七星洞二层"),
        xlqy3_shared::tr!("七星洞二层"),
        (13, 0),
        (14, 0),
        &[E::QiXingDong],
    ),
    daily(
        xlqy3_shared::tr!("花雨洞二层"),
        xlqy3_shared::tr!("花雨洞二层"),
        (13, 0),
        (14, 0),
        &[E::HuaYuNoon],
    ),
    daily(
        xlqy3_shared::tr!("赶走放火人"),
        xlqy3_shared::tr!("杭州城"),
        (14, 0),
        (15, 0),
        &[E::FangHuo],
    ),
    daily(
        xlqy3_shared::tr!("杭州城怪人"),
        xlqy3_shared::tr!("杭州城"),
        (15, 0),
        (16, 0),
        &[E::GuaiRen],
    ),
    daily(
        xlqy3_shared::tr!("锄草"),
        xlqy3_shared::tr!("杭州城"),
        (16, 0),
        (17, 0),
        &[E::ChuCao],
    ),
    daily(
        xlqy3_shared::tr!("驱赶年兽"),
        xlqy3_shared::tr!("杭州城"),
        (16, 0),
        (17, 0),
        &[E::NianShou],
    ),
    daily(
        xlqy3_shared::tr!("居民送礼"),
        xlqy3_shared::tr!("杭州城"),
        (17, 0),
        (18, 0),
        &[E::SongLi],
    ),
    daily(
        xlqy3_shared::tr!("农田保卫战"),
        xlqy3_shared::tr!("杭州城"),
        (17, 0),
        (18, 0),
        &[E::WuYi],
    ),
    daily(
        xlqy3_shared::tr!("五毒虫王"),
        xlqy3_shared::tr!("仙霞岭、天目山、天台山"),
        (19, 0),
        (19, 55),
        &[E::WuDu],
    ),
    daily(
        xlqy3_shared::tr!("万邪岭除邪"),
        xlqy3_shared::tr!("万邪岭"),
        (20, 0),
        (22, 0),
        &[E::ChuXie],
    ),
    daily(
        xlqy3_shared::tr!("五行妖王"),
        xlqy3_shared::tr!("五行山山洞三"),
        (20, 0),
        (21, 0),
        &[E::WuXing],
    ),
    daily(
        xlqy3_shared::tr!("试炼幻境"),
        xlqy3_shared::tr!("试炼幻境"),
        (20, 0),
        (21, 0),
        &[E::Trial],
    ),
    daily(
        xlqy3_shared::tr!("七星洞二层·花雨洞二层"),
        xlqy3_shared::tr!("七星洞、花雨洞"),
        (20, 0),
        (22, 0),
        &[E::QiXingDong, E::HuaYuEvening],
    ),
    daily(
        xlqy3_shared::tr!("神魔大考验（青牛）"),
        xlqy3_shared::tr!("杭州城"),
        (20, 0),
        (22, 0),
        &[E::KaoYan],
    ),
    daily(
        xlqy3_shared::tr!("全服经验"),
        xlqy3_shared::tr!("全服"),
        (20, 0),
        (22, 0),
        &[E::GlobalExp],
    ),
];

/// The always-open treasure caves, listed instead of their timed rows while
/// the operations calendar flags their events `always_open`.
pub(crate) const ALL_DAY: [EventWindow; 2] = [
    daily(
        xlqy3_shared::tr!("七星洞二层"),
        xlqy3_shared::tr!("七星洞二层"),
        (0, 0),
        (24, 0),
        &[E::QiXingDong],
    ),
    daily(
        xlqy3_shared::tr!("花雨洞二层"),
        xlqy3_shared::tr!("花雨洞二层"),
        (0, 0),
        (24, 0),
        &[E::HuaYuNoon, E::HuaYuEvening],
    ),
];

/// Weekly activities (本周周常).
pub(crate) const WEEKLY: [(&str, &str); 3] = [
    (
        xlqy3_shared::tr!("怪物攻城"),
        xlqy3_shared::tr!("每周日 09:00-11:00，杭州城"),
    ),
    (
        xlqy3_shared::tr!("黄鹤楼地宫"),
        xlqy3_shared::tr!("每周日 10:00-16:00，黄鹤楼"),
    ),
    (
        xlqy3_shared::tr!("通天塔"),
        xlqy3_shared::tr!("全天开放，每周一 00:00 重置，杭州城活动大使处进入"),
    ),
];

fn minute_of(value: (u32, u32)) -> u16 {
    u16::try_from(value.0 * 60 + value.1).expect("schedule minute fits")
}

impl EventWindow {
    fn status(&self, all_day: bool) -> CalendarEventStatus {
        CalendarEventStatus {
            name: self.name.to_owned(),
            place: self.place.to_owned(),
            weekday: self
                .weekday
                .map_or(0, |day| u8::try_from(day.number_from_monday()).unwrap_or(0)),
            start_minute: minute_of(self.start),
            end_minute: minute_of(self.end),
            all_day,
        }
    }
}

/// Every row of the week as the operations `calendar` has it on `date`:
/// timed rows whose events run their procedures, then the always-open caves.
pub(crate) fn week_rows(calendar: &EventCalendar, date: NaiveDate) -> Vec<CalendarEventStatus> {
    let timed = EVENTS
        .iter()
        .filter(|row| {
            row.events.iter().any(|event| {
                calendar.event_enabled(*event, date) && !calendar.event_always_open(*event, date)
            })
        })
        .map(|row| row.status(false));
    let all_day = ALL_DAY
        .iter()
        .filter(|row| {
            row.events
                .iter()
                .any(|event| calendar.event_always_open(*event, date))
        })
        .map(|row| row.status(true));
    let mut rows: Vec<_> = all_day.chain(timed).collect();
    rows.sort_by_key(|row| (!row.all_day, row.start_minute));
    rows
}

/// Weekday number (1..7 = Monday..Sunday) and minute of the day of `now`.
pub(crate) fn clock(date: NaiveDate, now: NaiveTime) -> (u8, u16) {
    (
        u8::try_from(date.weekday().number_from_monday()).unwrap_or(1),
        u16::try_from(now.hour() * 60 + now.minute()).unwrap_or(0),
    )
}

/// `rows` that run on `weekday`.
pub(crate) fn on_day(rows: &[CalendarEventStatus], weekday: u8) -> Vec<&CalendarEventStatus> {
    rows.iter().filter(|row| row.runs_on(weekday)).collect()
}

/// Rows of `weekday` still running at `minute` (all-day rows always are).
pub(crate) fn running_now(
    rows: &[CalendarEventStatus],
    weekday: u8,
    minute: u16,
) -> Vec<&CalendarEventStatus> {
    on_day(rows, weekday)
        .into_iter()
        .filter(|row| row.all_day || (row.start_minute <= minute && minute < row.end_minute))
        .collect()
}

/// Timed rows of `weekday` that have not started yet at `minute`.
pub(crate) fn upcoming_today(
    rows: &[CalendarEventStatus],
    weekday: u8,
    minute: u16,
) -> Vec<&CalendarEventStatus> {
    on_day(rows, weekday)
        .into_iter()
        .filter(|row| !row.all_day && row.start_minute > minute)
        .collect()
}

#[cfg(test)]
#[path = "schedule_tests.rs"]
mod tests;
