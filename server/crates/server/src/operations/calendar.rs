//! Versioned event calendar (`data/operations/event_calendar.json`, design
//! §3.8): which minute-script timed events run, on which dates, and the
//! reward multipliers (e.g. double-experience weekends).
//!
//! The declaration lists every ported minute-script event of
//! `world/source_activity_minute` exactly once with an enable flag and an
//! optional inclusive date range; outside its range (or disabled) the event's
//! port is simply not called that minute. Multipliers scale kill experience,
//! kill 元神 or the 全服经验 `AddExpToAll` value while their date range and
//! weekday filter match; several active multipliers of one kind take the
//! largest. Read once at startup and validated fail-closed (format, version,
//! unknown fields, unknown or missing event ids, bad dates, ranges or
//! percentages, `always_open` on an event without an always-open port);
//! never served.
//!
//! `always_open` (remake rule, user decision 2026-11-19, "时间开放也一直都
//! 开放，用户想挂机就挂机") turns a treasure-cave activity into a permanent
//! map: instead of the timed procedure, its boss/wave rows stay on the map as
//! ordinary respawning monsters, its entry scripts and its maps' death
//! scripts see every `CheckTime` as inside the window. Only the 七星洞二层
//! (`qi_xing_dong`) and 花雨洞二层 (`hua_yu_evening`, `hua_yu_noon`) events
//! support it; clearing the flag restores the source windows unchanged. See
//! `world::source_activity_minute::always_open`.

use std::collections::HashSet;
use std::path::Path;

use anyhow::{bail, ensure, Context, Result};
use chrono::{Datelike, NaiveDate, NaiveTime, Weekday};
use serde::Deserialize;

#[cfg(test)]
pub(crate) const PATH: &str = "operations/event_calendar.json";
const FORMAT: &str = "xlqy-event-calendar";
const VERSION: u32 = 1;

/// A ported `每分钟脚本.txt` procedure (or procedure group), in `Main` order.
/// The 知识竞赛 (`SendQuestionToAll`) branch is intentionally absent: the
/// quiz was removed on 2026-11-19, and a calendar still declaring the old
/// `question` id fails closed as an unknown event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum MinuteEvent {
    ChuXie,
    QiXingDong,
    ChuCao,
    FangHuo,
    GuaiRen,
    SongLi,
    JinZhu,
    NianShou,
    WuXing,
    KaoYan,
    MonsterSiege,
    Maze,
    Trial,
    HuaYuEvening,
    HuaYuNoon,
    WuDu,
    WuYi,
    GlobalExp,
}

/// One event's identity and its GM start/stop window (server local time).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EventInfo {
    pub(crate) event: MinuteEvent,
    pub(crate) id: &'static str,
    pub(crate) name: &'static str,
    /// Virtual start time used by a GM "start now" (after any inclusive
    /// one-minute warning branch, which would otherwise return first).
    pub(crate) start: (u32, u32),
    /// Length of the run a GM start replays, in minutes.
    pub(crate) minutes: u32,
    /// Virtual time whose branch closes the event (GM stop / end of a GM
    /// start); likewise past the inclusive closing warning.
    pub(crate) close: (u32, u32),
    /// Only on Sundays (`Main`'s `DayOfWeek` gate).
    pub(crate) sunday: bool,
}

const fn info(
    event: MinuteEvent,
    id: &'static str,
    name: &'static str,
    start: (u32, u32),
    minutes: u32,
    close: (u32, u32),
    sunday: bool,
) -> EventInfo {
    EventInfo {
        event,
        id,
        name,
        start,
        minutes,
        close,
        sunday,
    }
}

/// `Main` order of the ported procedures.
pub(crate) const EVENTS: [EventInfo; 18] = [
    info(
        MinuteEvent::ChuXie,
        "chu_xie",
        xlqy3_shared::tr!("万邪岭除邪"),
        (20, 0),
        15,
        (20, 15),
        false,
    ),
    info(
        MinuteEvent::QiXingDong,
        "qi_xing_dong",
        "七星洞二层",
        (13, 1),
        59,
        (14, 1),
        false,
    ),
    info(
        MinuteEvent::ChuCao,
        "chu_cao",
        xlqy3_shared::tr!("锄草"),
        (16, 0),
        60,
        (17, 1),
        false,
    ),
    info(
        MinuteEvent::FangHuo,
        "fang_huo",
        xlqy3_shared::tr!("赶走放火人"),
        (14, 0),
        60,
        (15, 0),
        false,
    ),
    info(
        MinuteEvent::GuaiRen,
        "guai_ren",
        "杭州城怪人",
        (15, 0),
        61,
        (16, 1),
        false,
    ),
    info(
        MinuteEvent::SongLi,
        "song_li",
        xlqy3_shared::tr!("居民送礼"),
        (17, 0),
        60,
        (18, 1),
        false,
    ),
    info(
        MinuteEvent::JinZhu,
        "jin_zhu",
        xlqy3_shared::tr!("小金猪·灵鼠"),
        (8, 0),
        240,
        (12, 0),
        false,
    ),
    info(
        MinuteEvent::NianShou,
        "nian_shou",
        xlqy3_shared::tr!("驱赶年兽"),
        (16, 0),
        60,
        (17, 0),
        false,
    ),
    info(
        MinuteEvent::WuXing,
        "wu_xing",
        "五行妖王",
        (12, 0),
        15,
        (12, 15),
        false,
    ),
    info(
        MinuteEvent::KaoYan,
        "kao_yan",
        xlqy3_shared::tr!("神魔大考验（青牛）"),
        (20, 0),
        120,
        (22, 0),
        false,
    ),
    info(
        MinuteEvent::MonsterSiege,
        "monster_siege",
        xlqy3_shared::tr!("怪物攻城"),
        (8, 55),
        125,
        (11, 3),
        true,
    ),
    info(
        MinuteEvent::Maze,
        "maze",
        xlqy3_shared::tr!("黄鹤楼地宫"),
        (9, 55),
        365,
        (16, 0),
        true,
    ),
    info(
        MinuteEvent::Trial,
        "trial",
        "试炼幻境",
        (12, 0),
        10,
        (12, 10),
        false,
    ),
    info(
        MinuteEvent::HuaYuEvening,
        "hua_yu_evening",
        xlqy3_shared::tr!("花雨洞二层（20点）"),
        (20, 1),
        119,
        (22, 1),
        false,
    ),
    info(
        MinuteEvent::HuaYuNoon,
        "hua_yu_noon",
        xlqy3_shared::tr!("花雨洞二层（13点）"),
        (13, 1),
        59,
        (14, 1),
        false,
    ),
    info(
        MinuteEvent::WuDu,
        "wu_du",
        "五毒虫王",
        (11, 0),
        55,
        (11, 56),
        false,
    ),
    info(
        MinuteEvent::WuYi,
        "wu_yi",
        xlqy3_shared::tr!("农田保卫战"),
        (17, 0),
        60,
        (18, 1),
        false,
    ),
    info(
        MinuteEvent::GlobalExp,
        "global_exp",
        xlqy3_shared::tr!("全服经验"),
        (20, 0),
        120,
        (22, 1),
        false,
    ),
];

impl MinuteEvent {
    /// Whether the event has an always-open port (the 七星洞二层 and 花雨洞二层
    /// treasure-cave activities).
    pub(crate) const fn supports_always_open(self) -> bool {
        matches!(
            self,
            Self::QiXingDong | Self::HuaYuEvening | Self::HuaYuNoon
        )
    }

    pub(crate) fn info(self) -> &'static EventInfo {
        EVENTS
            .iter()
            .find(|info| info.event == self)
            .expect("every minute event is listed")
    }

    pub(crate) fn from_id(id: &str) -> Option<Self> {
        EVENTS
            .iter()
            .find(|info| info.id == id || info.name == id)
            .map(|info| info.event)
    }
}

impl EventInfo {
    pub(crate) fn start_time(&self) -> NaiveTime {
        NaiveTime::from_hms_opt(self.start.0, self.start.1, 0).expect("valid event start")
    }

    pub(crate) fn close_time(&self) -> NaiveTime {
        NaiveTime::from_hms_opt(self.close.0, self.close.1, 0).expect("valid event close")
    }
}

/// What a multiplier scales.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum MultiplierKind {
    /// Experience of a monster kill (after the source 双倍/三倍 flags).
    KillExp,
    /// 元神 of a monster kill.
    KillNumen,
    /// The minute script's 全服经验 `AddExpToAll` value.
    GlobalExp,
}

impl MultiplierKind {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::KillExp => xlqy3_shared::tr!("打怪经验"),
            Self::KillNumen => xlqy3_shared::tr!("打怪元神"),
            Self::GlobalExp => xlqy3_shared::tr!("全服经验"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DeclaredWeekday {
    Mon,
    Tue,
    Wed,
    Thu,
    Fri,
    Sat,
    Sun,
}

impl DeclaredWeekday {
    fn weekday(self) -> Weekday {
        match self {
            Self::Mon => Weekday::Mon,
            Self::Tue => Weekday::Tue,
            Self::Wed => Weekday::Wed,
            Self::Thu => Weekday::Thu,
            Self::Fri => Weekday::Fri,
            Self::Sat => Weekday::Sat,
            Self::Sun => Weekday::Sun,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DeclaredEvent {
    pub(crate) id: String,
    pub(crate) enabled: bool,
    #[serde(default)]
    pub(crate) from: Option<String>,
    #[serde(default)]
    pub(crate) to: Option<String>,
    /// Remake rule: the activity's map is permanently open (see module doc).
    #[serde(default)]
    pub(crate) always_open: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DeclaredMultiplier {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) enabled: bool,
    pub(crate) kind: MultiplierKind,
    pub(crate) percent: u32,
    #[serde(default)]
    pub(crate) from: Option<String>,
    #[serde(default)]
    pub(crate) to: Option<String>,
    #[serde(default)]
    pub(crate) weekdays: Vec<DeclaredWeekday>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Declaration {
    pub(crate) format: String,
    pub(crate) version: u32,
    #[allow(dead_code)] // provenance for reviewers
    pub(crate) provenance: String,
    pub(crate) events: Vec<DeclaredEvent>,
    pub(crate) multipliers: Vec<DeclaredMultiplier>,
}

/// Inclusive date range; open ends match every date.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct DateRange {
    pub(crate) from: Option<NaiveDate>,
    pub(crate) to: Option<NaiveDate>,
}

impl DateRange {
    pub(crate) fn contains(&self, date: NaiveDate) -> bool {
        self.from.is_none_or(|from| date >= from) && self.to.is_none_or(|to| date <= to)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EventRule {
    pub(crate) enabled: bool,
    pub(crate) range: DateRange,
    /// Permanently open instead of the timed procedure (only for events whose
    /// [`MinuteEvent::supports_always_open`]).
    pub(crate) always_open: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Multiplier {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) enabled: bool,
    pub(crate) kind: MultiplierKind,
    pub(crate) percent: u32,
    pub(crate) range: DateRange,
    /// Empty: every day.
    pub(crate) weekdays: Vec<Weekday>,
}

impl Multiplier {
    pub(crate) fn active_on(&self, date: NaiveDate) -> bool {
        self.enabled
            && self.range.contains(date)
            && (self.weekdays.is_empty() || self.weekdays.contains(&date.weekday()))
    }
}

/// The validated calendar. The default (no declaration) runs every event
/// every day with no multiplier, exactly like the source script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EventCalendar {
    /// Indexed like [`EVENTS`].
    pub(crate) events: Vec<EventRule>,
    pub(crate) multipliers: Vec<Multiplier>,
}

impl Default for EventCalendar {
    fn default() -> Self {
        Self {
            events: vec![
                EventRule {
                    enabled: true,
                    range: DateRange::default(),
                    always_open: false,
                };
                EVENTS.len()
            ],
            multipliers: Vec::new(),
        }
    }
}

fn parse_date(text: &Option<String>, what: &str) -> Result<Option<NaiveDate>> {
    text.as_deref()
        .map(|text| {
            NaiveDate::parse_from_str(text, "%Y-%m-%d")
                .with_context(|| format!("{what}: bad date '{text}'"))
        })
        .transpose()
}

fn range(from: &Option<String>, to: &Option<String>, what: &str) -> Result<DateRange> {
    let range = DateRange {
        from: parse_date(from, what)?,
        to: parse_date(to, what)?,
    };
    if let (Some(from), Some(to)) = (range.from, range.to) {
        ensure!(from <= to, "{what}: date range ends before it starts");
    }
    Ok(range)
}

impl EventCalendar {
    pub(crate) fn load(data_root: &Path) -> Result<Self> {
        let path = data_root.join(crate::world_tables_fbs::WORLD_TABLES_FILE);
        let raw = std::fs::read(&path).with_context(|| format!("read {}", path.display()))?;
        let declaration = crate::world_tables_fbs::goals_gifts::decode_event_calendar(&raw)
            .with_context(|| format!("decode {}", path.display()))?;
        Self::build(declaration)
    }

    fn build(declaration: Declaration) -> Result<Self> {
        ensure!(
            declaration.format == FORMAT && declaration.version == VERSION,
            "unsupported event calendar {} v{}",
            declaration.format,
            declaration.version
        );
        let mut events = vec![None; EVENTS.len()];
        for declared in &declaration.events {
            let Some(index) = EVENTS.iter().position(|info| info.id == declared.id) else {
                bail!("event calendar names unknown event '{}'", declared.id);
            };
            ensure!(
                events[index].is_none(),
                "event '{}' is declared twice",
                declared.id
            );
            ensure!(
                !declared.always_open || EVENTS[index].event.supports_always_open(),
                "event '{}' has no always-open port",
                declared.id
            );
            events[index] = Some(EventRule {
                enabled: declared.enabled,
                range: range(&declared.from, &declared.to, &declared.id)?,
                always_open: declared.always_open,
            });
        }
        let events = events
            .into_iter()
            .zip(EVENTS.iter())
            .map(|(rule, info)| {
                rule.with_context(|| format!("event '{}' is not declared", info.id))
            })
            .collect::<Result<Vec<_>>>()?;
        let mut ids = HashSet::new();
        let mut multipliers = Vec::new();
        for declared in &declaration.multipliers {
            ensure!(
                ids.insert(declared.id.as_str()),
                "multiplier '{}' is declared twice",
                declared.id
            );
            ensure!(
                (100..=500).contains(&declared.percent),
                "multiplier '{}' percent must be 100..=500",
                declared.id
            );
            ensure!(
                !declared.name.trim().is_empty(),
                "multiplier '{}' has no name",
                declared.id
            );
            multipliers.push(Multiplier {
                id: declared.id.clone(),
                name: declared.name.clone(),
                enabled: declared.enabled,
                kind: declared.kind,
                percent: declared.percent,
                range: range(&declared.from, &declared.to, &declared.id)?,
                weekdays: declared.weekdays.iter().map(|day| day.weekday()).collect(),
            });
        }
        Ok(Self {
            events,
            multipliers,
        })
    }

    /// Whether `event` runs by calendar on `date`.
    pub(crate) fn event_enabled(&self, event: MinuteEvent, date: NaiveDate) -> bool {
        EVENTS
            .iter()
            .position(|info| info.event == event)
            .and_then(|index| self.events.get(index))
            .is_none_or(|rule| rule.enabled && rule.range.contains(date))
    }

    /// Whether `event` is permanently open on `date`: enabled, inside its
    /// date range and flagged `always_open`. Its timed procedure is then not
    /// run at all.
    pub(crate) fn event_always_open(&self, event: MinuteEvent, date: NaiveDate) -> bool {
        EVENTS
            .iter()
            .position(|info| info.event == event)
            .and_then(|index| self.events.get(index))
            .is_some_and(|rule| rule.always_open && rule.enabled && rule.range.contains(date))
    }

    /// The largest active percentage of `kind` on `date` (100 when none).
    pub(crate) fn percent(&self, kind: MultiplierKind, date: NaiveDate) -> u32 {
        self.multipliers
            .iter()
            .filter(|multiplier| multiplier.kind == kind && multiplier.active_on(date))
            .map(|multiplier| multiplier.percent)
            .max()
            .unwrap_or(100)
    }

    /// Scale `value` by the active `kind` multiplier on `date`.
    pub(crate) fn scale(&self, kind: MultiplierKind, date: NaiveDate, value: i64) -> i64 {
        let percent = self.percent(kind, date);
        if percent == 100 {
            value
        } else {
            value.saturating_mul(i64::from(percent)) / 100
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn production() -> serde_json::Value {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../data")
            .join(PATH);
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    }

    fn build_value(value: serde_json::Value) -> Result<EventCalendar> {
        EventCalendar::build(serde_json::from_value(value)?)
    }

    fn date(text: &str) -> NaiveDate {
        NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn production_calendar_loads_and_lists_every_event() {
        // Arrange
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");

        // Act
        let calendar = EventCalendar::load(&data).expect("production calendar");

        // Assert
        assert_eq!(calendar.events.len(), EVENTS.len());
        assert!(calendar
            .multipliers
            .iter()
            .any(|multiplier| multiplier.kind == MultiplierKind::KillExp));
    }

    #[test]
    fn a_disabled_event_does_not_run() {
        // Arrange
        let mut value = production();
        value["events"][1]["enabled"] = false.into();
        let calendar = build_value(value).unwrap();

        // Act
        let enabled = calendar.event_enabled(MinuteEvent::QiXingDong, date("2026-11-19"));

        // Assert
        assert!(!enabled);
        assert!(calendar.event_enabled(MinuteEvent::ChuXie, date("2026-11-19")));
    }

    #[test]
    fn an_event_runs_only_inside_its_date_range() {
        // Arrange
        let mut value = production();
        value["events"][0]["from"] = "2026-12-01".into();
        value["events"][0]["to"] = "2026-12-03".into();
        let calendar = build_value(value).unwrap();

        // Act
        let before = calendar.event_enabled(MinuteEvent::ChuXie, date("2026-11-30"));
        let inside = calendar.event_enabled(MinuteEvent::ChuXie, date("2026-12-03"));
        let after = calendar.event_enabled(MinuteEvent::ChuXie, date("2026-12-04"));

        // Assert
        assert_eq!((before, inside, after), (false, true, false));
    }

    #[test]
    fn a_weekend_multiplier_doubles_only_on_its_weekdays() {
        // Arrange
        let mut value = production();
        value["multipliers"] = serde_json::json!([{
            "id": "weekend", "name": "周末双倍经验", "enabled": true, "kind": "kill_exp",
            "percent": 200, "weekdays": ["sat", "sun"]
        }]);
        let calendar = build_value(value).unwrap();

        // Act
        let saturday = calendar.scale(MultiplierKind::KillExp, date("2026-11-21"), 150);
        let thursday = calendar.scale(MultiplierKind::KillExp, date("2026-11-19"), 150);
        let numen = calendar.scale(MultiplierKind::KillNumen, date("2026-11-21"), 150);

        // Assert
        assert_eq!((saturday, thursday, numen), (300, 150, 150));
    }

    #[test]
    fn the_default_calendar_runs_everything_without_multipliers() {
        // Arrange
        let calendar = EventCalendar::default();

        // Act
        let all = EVENTS
            .iter()
            .all(|info| calendar.event_enabled(info.event, date("2026-11-19")));

        // Assert
        assert!(all);
        assert_eq!(
            calendar.percent(MultiplierKind::GlobalExp, date("2026-11-19")),
            100
        );
    }

    #[test]
    fn production_calendar_keeps_the_treasure_caves_always_open() {
        // Arrange
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let calendar = EventCalendar::load(&data).expect("production calendar");

        // Act
        let open: Vec<_> = EVENTS
            .iter()
            .filter(|info| calendar.event_always_open(info.event, date("2026-11-19")))
            .map(|info| info.id)
            .collect();

        // Assert: user decision 2026-11-19 (七星洞二层 and 花雨洞二层).
        assert_eq!(open, ["qi_xing_dong", "hua_yu_evening", "hua_yu_noon"]);
    }

    #[test]
    fn new_year_has_the_drops_of_its_days_and_no_more_numen() {
        use xlqy3_shared::v3::config::V3ConfigBundle;
        use xlqy3_shared::v3::dynamic_rates::resolve_calendar_period;

        // Arrange
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let calendar = EventCalendar::load(&data).expect("production calendar");
        let rates = V3ConfigBundle::load_from_dir(&data.join("v3")).unwrap();
        let events = |day: NaiveDate| -> Vec<_> {
            EVENTS
                .iter()
                .map(|info| {
                    let enabled = calendar.event_enabled(info.event, day);
                    (enabled, calendar.event_always_open(info.event, day))
                })
                .collect()
        };
        let ordinary = events(date("2026-12-23"));

        // Equipment, gold affixes, rare drops, time of bosses, 天兽令.
        for (day, wanted) in [
            // The holiday.
            ("2027-01-01", [1.6, 1.8, 2.0, 0.65, 0.005]),
            // A weekend.
            ("2027-01-02", [1.35, 1.4, 1.5, 0.8, 0.002]),
            ("2027-01-03", [1.35, 1.4, 1.5, 0.8, 0.002]),
        ] {
            let day = date(day);
            for hour in [0, 12, 20, 23] {
                // Act
                let beijing = day.and_hms_opt(hour, 0, 0).unwrap().and_utc();
                let now = beijing.timestamp_millis() - 8 * 3_600_000;
                let period = resolve_calendar_period(now as u64, &rates.dynamic_rates);

                // Assert
                let drops = [
                    period.equip_drop_mult,
                    period.gold_affix_mult,
                    period.rare_drop_mult,
                    period.boss_respawn_mult,
                    period.bonus_beast_token_chance,
                ];
                assert_eq!(drops, wanted, "{day} at {hour}");
            }
            assert_eq!(events(day), ordinary, "{day}");
            let kinds = [
                MultiplierKind::KillNumen,
                MultiplierKind::KillExp,
                MultiplierKind::GlobalExp,
            ];
            let percents = kinds.map(|kind| calendar.percent(kind, day));
            assert_eq!(percents, [100, 100, 100], "{day}");
        }
    }

    #[test]
    fn clearing_always_open_restores_the_timed_event() {
        // Arrange
        let mut value = production();
        value["events"][1]["always_open"] = false.into();
        let calendar = build_value(value).unwrap();

        // Act
        let always_open = calendar.event_always_open(MinuteEvent::QiXingDong, date("2026-11-19"));
        let enabled = calendar.event_enabled(MinuteEvent::QiXingDong, date("2026-11-19"));

        // Assert
        assert_eq!((always_open, enabled), (false, true));
    }

    #[test]
    fn a_disabled_or_out_of_range_always_open_event_is_closed() {
        // Arrange
        let mut value = production();
        value["events"][1]["enabled"] = false.into();
        value["events"][13]["to"] = "2026-11-18".into();
        let calendar = build_value(value).unwrap();

        // Act
        let qi_xing = calendar.event_always_open(MinuteEvent::QiXingDong, date("2026-11-19"));
        let hua_yu = calendar.event_always_open(MinuteEvent::HuaYuEvening, date("2026-11-19"));

        // Assert
        assert_eq!((qi_xing, hua_yu), (false, false));
    }

    #[test]
    fn always_open_on_an_event_without_a_port_fails_closed() {
        // Arrange
        let mut value = production();
        value["events"][0]["always_open"] = true.into();

        // Act
        let result = build_value(value);

        // Assert
        assert!(result.is_err());
    }

    #[test]
    fn unknown_event_id_fails_closed() {
        // Arrange
        let mut value = production();
        value["events"][0]["id"] = "pk_arena".into();

        // Act
        let result = build_value(value);

        // Assert
        assert!(result.is_err());
    }

    #[test]
    fn a_missing_event_fails_closed() {
        // Arrange
        let mut value = production();
        value["events"].as_array_mut().unwrap().pop();

        // Act
        let result = build_value(value);

        // Assert
        assert!(result.is_err());
    }

    #[test]
    fn unknown_version_fails_closed() {
        // Arrange
        let mut value = production();
        value["version"] = 2.into();

        // Act
        let result = build_value(value);

        // Assert
        assert!(result.is_err());
    }

    #[test]
    fn an_out_of_range_percent_fails_closed() {
        // Arrange
        let mut value = production();
        value["multipliers"][0]["percent"] = 1_000.into();

        // Act
        let result = build_value(value);

        // Assert
        assert!(result.is_err());
    }

    #[test]
    fn a_reversed_date_range_fails_closed() {
        // Arrange
        let mut value = production();
        value["events"][0]["from"] = "2026-12-05".into();
        value["events"][0]["to"] = "2026-12-01".into();

        // Act
        let result = build_value(value);

        // Assert
        assert!(result.is_err());
    }

    #[test]
    fn every_event_id_resolves() {
        // Arrange
        let ids: Vec<_> = EVENTS.iter().map(|info| info.id).collect();

        // Act
        let resolved: Vec<_> = ids
            .iter()
            .filter_map(|id| MinuteEvent::from_id(id))
            .collect();

        // Assert
        assert_eq!(resolved.len(), EVENTS.len());
        assert_eq!(
            MinuteEvent::from_id("怪物攻城"),
            Some(MinuteEvent::MonsterSiege)
        );
    }
}
