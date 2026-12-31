//! Player activity from the game server's log: events, sessions, figures.
//!
//! Pure functions over the server's `tracing` lines at info level, as written
//! by `server/crates/server/src/ws.rs`, `ws/session_handler.rs` and
//! `session.rs`. No I/O happens here.
//!
//! A session runs from a character's first `[ws] 'name' in 'map'` line to the
//! line that ends its connection (saved, left, taken over, saving for a
//! restart, offline trust expired). A server start ends every open session at
//! the last event the old process logged, so a crash undercounts rather than
//! overcounts. Another character of the same account entering ends the
//! previous one.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::LazyLock;

use regex::Regex;

pub const HOUR_MS: i64 = 3_600_000;
pub const DAY_MS: i64 = 24 * HOUR_MS;
/// A resume line comes right before the resumed character's enter line.
const RESUME_LINK_MS: i64 = 3_000;

/// Lines worth fetching from the server (a superset of the parsed ones), for
/// `grep -E` on the game host.
pub const REMOTE_GREP: &str = r"\[ws\] '|\[act\] |resumed after a dropped connection|refused: |process player removed|WebSocket server on |server stopped after saving every session";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    Enter,
    Save,
    Leave,
    Takeover,
    RestartSave,
    TrustEnd,
    Resume,
    Refused,
    ServerStart,
    ServerStop,
}

impl Kind {
    /// The name stored in the history database.
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Enter => "enter",
            Kind::Save => "save",
            Kind::Leave => "leave",
            Kind::Takeover => "takeover",
            Kind::RestartSave => "restart_save",
            Kind::TrustEnd => "trust_end",
            Kind::Resume => "resume",
            Kind::Refused => "refused",
            Kind::ServerStart => "server_start",
            Kind::ServerStop => "server_stop",
        }
    }

    pub fn parse(name: &str) -> Option<Kind> {
        Some(match name {
            "enter" => Kind::Enter,
            "save" => Kind::Save,
            "leave" => Kind::Leave,
            "takeover" => Kind::Takeover,
            "restart_save" => Kind::RestartSave,
            "trust_end" => Kind::TrustEnd,
            "resume" => Kind::Resume,
            "refused" => Kind::Refused,
            "server_start" => Kind::ServerStart,
            "server_stop" => Kind::ServerStop,
            _ => return None,
        })
    }

    fn closes_session(self) -> bool {
        matches!(self, Kind::Save | Kind::Leave | Kind::Takeover | Kind::RestartSave | Kind::TrustEnd)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub ts_ms: i64,
    pub kind: Kind,
    pub character: String,
    pub account: String,
    pub detail: String,
}

impl Event {
    pub fn new(ts_ms: i64, kind: Kind) -> Self {
        Event { ts_ms, kind, character: String::new(), account: String::new(), detail: String::new() }
    }
}

/// How a session ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Online,
    By(Kind),
    Server,
    Switch,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub character: String,
    pub account: String,
    pub start_ms: i64,
    pub end_ms: Option<i64>,
    pub end: End,
    pub maps: Vec<String>,
}

impl Session {
    pub fn end_or(&self, now_ms: i64) -> i64 {
        self.end_ms.unwrap_or(now_ms.max(self.start_ms))
    }

    pub fn overlap_ms(&self, start_ms: i64, end_ms: i64, now_ms: i64) -> i64 {
        (self.end_or(now_ms).min(end_ms) - self.start_ms.max(start_ms)).max(0)
    }

    /// The account, or `?name` when the character's account is unknown.
    pub fn account_key(&self) -> String {
        if self.account.is_empty() {
            format!("?{}", self.character)
        } else {
            self.account.clone()
        }
    }
}

static ANSI: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\x1b\[[0-9;]*m").unwrap());
static HEAD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?P<ts>\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d+)?)Z\s+(?:TRACE|DEBUG|INFO|WARN|ERROR)\s+\S+?:\s(?P<msg>.*)$",
    )
    .unwrap()
});
static RULES: LazyLock<Vec<(Kind, Regex)>> = LazyLock::new(|| {
    [
        (Kind::Enter, r"\[ws\] '(?P<character>.+)' in '(?P<detail>.*)'"),
        (Kind::Save, r"\[ws\] '(?P<character>.+)' saved"),
        (Kind::Leave, r"\[ws\] '(?P<character>.+)' left: (?P<detail>.*)"),
        (Kind::Takeover, r"\[ws\] '(?P<character>.+)' taken over by a newer login"),
        (Kind::RestartSave, r"\[ws\] '(?P<character>.+)' saving for a server restart"),
        (Kind::TrustEnd, r"offline-trust time expired; process player removed character=(?P<character>.+)"),
        (Kind::Resume, r"resumed after a dropped connection account=(?P<account>.+)"),
        (Kind::Refused, r"(?P<detail>(?:login|resume) refused: [^=]*?)(?: (?:account=(?P<account>.+?)(?: \w+=\S*)*|\w+=.*))?"),
        (Kind::ServerStart, r"WebSocket server on .*"),
        (Kind::ServerStop, r"server stopped after saving every session"),
    ]
    .into_iter()
    .map(|(kind, rule)| (kind, Regex::new(&format!("^(?:{rule})$")).unwrap()))
    .collect()
});

/// `2026-12-07T04:39:06.908218` (UTC) → Unix milliseconds.
pub fn ts_ms(text: &str) -> Option<i64> {
    let number = |range: std::ops::Range<usize>| text.get(range)?.parse::<i64>().ok();
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    let (hour, minute, second) = (number(11..13)?, number(14..16)?, number(17..19)?);
    let millis = match text.get(19..) {
        Some(fraction) if fraction.starts_with('.') => {
            let digits: String = fraction[1..].chars().chain("000".chars()).take(3).collect();
            digits.parse::<i64>().ok()?
        }
        _ => 0,
    };
    let days = days_from_civil(year, month, day);
    Some(((days * 24 + hour) * 60 + minute) * 60_000 + second * 1000 + millis)
}

/// Days since 1970-01-01 of a proleptic Gregorian date (H. Hinnant's algorithm).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// One server log line → its time (Unix ms) and message, without colours.
pub fn split_line(line: &str) -> Option<(i64, String)> {
    let clean = ANSI.replace_all(line.trim_end_matches(['\r', '\n']), "");
    let head = HEAD.captures(&clean)?;
    let message = head.name("msg")?.as_str().trim_end().to_string();
    Some((ts_ms(head.name("ts")?.as_str())?, message))
}

/// One server log line → an `Event`, or None for lines that do not matter.
pub fn parse_line(line: &str) -> Option<Event> {
    let (ts_ms, message) = split_line(line)?;
    let message = message.as_str();
    for (kind, rule) in RULES.iter() {
        if let Some(found) = rule.captures(message) {
            let group = |name: &str| found.name(name).map(|m| m.as_str().trim().to_string()).unwrap_or_default();
            return Some(Event {
                ts_ms,
                kind: *kind,
                character: group("character"),
                account: group("account"),
                detail: group("detail"),
            });
        }
    }
    None
}

/// Character → account: the save snapshot first, then resume lines.
pub fn infer_accounts(events: &[Event], known: &HashMap<String, String>) -> HashMap<String, String> {
    let mut accounts = known.clone();
    let mut pending: Option<&Event> = None;
    for event in sorted(events) {
        match event.kind {
            Kind::Resume => pending = Some(event),
            Kind::Enter => {
                if let Some(resume) = pending.take() {
                    if event.ts_ms - resume.ts_ms <= RESUME_LINK_MS {
                        accounts.entry(event.character.clone()).or_insert_with(|| resume.account.clone());
                    }
                }
            }
            _ => {}
        }
    }
    accounts
}

fn sorted(events: &[Event]) -> Vec<&Event> {
    let mut order: Vec<&Event> = events.iter().collect();
    order.sort_by_key(|e| e.ts_ms); // stable: ties keep the log order
    order
}

pub fn build_sessions(events: &[Event], accounts: &HashMap<String, String>) -> Vec<Session> {
    let mut sessions: Vec<Session> = Vec::new();
    let mut open: HashMap<String, usize> = HashMap::new();
    let mut previous_ms: Option<i64> = None;
    for event in sorted(events) {
        match event.kind {
            Kind::ServerStart | Kind::ServerStop => {
                // A start means the old process is gone: end its sessions at
                // the last thing it logged (a crash leaves no closing lines).
                let end = match event.kind {
                    Kind::ServerStop => event.ts_ms,
                    _ => previous_ms.unwrap_or(event.ts_ms),
                };
                for (_, index) in open.drain() {
                    let session = &mut sessions[index];
                    session.end_ms = Some(end.max(session.start_ms));
                    session.end = End::Server;
                }
            }
            Kind::Enter => match open.get(&event.character) {
                Some(&index) => {
                    let session = &mut sessions[index];
                    if session.maps.last() != Some(&event.detail) {
                        session.maps.push(event.detail.clone());
                    }
                }
                None => {
                    let account = accounts.get(&event.character).cloned().unwrap_or_default();
                    if !account.is_empty() {
                        let others: Vec<String> = open
                            .iter()
                            .filter(|(_, &i)| sessions[i].account == account)
                            .map(|(name, _)| name.clone())
                            .collect();
                        for name in others {
                            let index = open.remove(&name).unwrap();
                            sessions[index].end_ms = Some(event.ts_ms);
                            sessions[index].end = End::Switch;
                        }
                    }
                    open.insert(event.character.clone(), sessions.len());
                    sessions.push(Session {
                        character: event.character.clone(),
                        account,
                        start_ms: event.ts_ms,
                        end_ms: None,
                        end: End::Online,
                        maps: vec![event.detail.clone()],
                    });
                }
            },
            kind if kind.closes_session() => {
                if let Some(index) = open.remove(&event.character) {
                    sessions[index].end_ms = Some(event.ts_ms);
                    sessions[index].end = End::By(kind);
                }
            }
            _ => {}
        }
        previous_ms = Some(event.ts_ms);
    }
    sessions
}

/// Local day number (days since 1970-01-01 in the local time zone).
pub fn local_day(ms: i64, tz_offset_ms: i64) -> i64 {
    (ms + tz_offset_ms).div_euclid(DAY_MS)
}

/// The UTC instant a local day starts.
pub fn day_start_ms(day: i64, tz_offset_ms: i64) -> i64 {
    day * DAY_MS - tz_offset_ms
}

fn edges(sessions: &[&Session], start_ms: i64, end_ms: i64, now_ms: i64) -> Vec<(i64, i32)> {
    let mut edges = Vec::new();
    for session in sessions {
        let begin = session.start_ms.max(start_ms);
        let finish = session.end_or(now_ms).min(end_ms);
        if finish > begin {
            edges.push((begin, 1));
            edges.push((finish, -1));
        }
    }
    edges.sort(); // at the same instant a leave (-1) counts before an enter (+1)
    edges
}

/// Most sessions at once inside the window, and when that was first reached.
pub fn peak(sessions: &[&Session], start_ms: i64, end_ms: i64, now_ms: i64) -> (u32, Option<i64>) {
    let (mut best, mut at, mut current) = (0i32, None, 0i32);
    for (time, delta) in edges(sessions, start_ms, end_ms, now_ms) {
        current += delta;
        if current > best {
            best = current;
            at = Some(time);
        }
    }
    (best as u32, at)
}

/// Step series (time, sessions at once) from `start_ms` to `end_ms`.
pub fn concurrency(sessions: &[&Session], start_ms: i64, end_ms: i64, now_ms: i64) -> Vec<(i64, u32)> {
    let mut points: Vec<(i64, i32)> = vec![(start_ms, 0)];
    let mut current = 0;
    for (time, delta) in edges(sessions, start_ms, end_ms, now_ms) {
        current += delta;
        match points.last_mut() {
            Some(last) if last.0 == time => last.1 = current,
            _ => points.push((time, current)),
        }
    }
    points.push((end_ms, current));
    points.into_iter().map(|(t, c)| (t, c.max(0) as u32)).collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DayFigure {
    pub day: i64,
    pub start_ms: i64,
    pub accounts: BTreeSet<String>,
    pub characters: BTreeSet<String>,
    pub play_ms: i64,
    pub peak: u32,
    pub new_characters: Vec<String>,
}

pub fn daily(sessions: &[Session], days: &[i64], tz_offset_ms: i64, now_ms: i64) -> Vec<DayFigure> {
    let mut first_seen: BTreeMap<&str, i64> = BTreeMap::new();
    for s in sessions {
        let entry = first_seen.entry(s.character.as_str()).or_insert(s.start_ms);
        *entry = (*entry).min(s.start_ms);
    }
    days.iter()
        .map(|&day| {
            let start = day_start_ms(day, tz_offset_ms);
            let end = start + DAY_MS;
            let inside: Vec<&Session> = sessions.iter().filter(|s| s.overlap_ms(start, end, now_ms) > 0).collect();
            DayFigure {
                day,
                start_ms: start,
                accounts: inside.iter().map(|s| s.account_key()).collect(),
                characters: inside.iter().map(|s| s.character.clone()).collect(),
                play_ms: inside.iter().map(|s| s.overlap_ms(start, end, now_ms)).sum(),
                peak: peak(&inside, start, end, now_ms).0,
                new_characters: first_seen
                    .iter()
                    .filter(|(_, &at)| at >= start && at < end)
                    .map(|(name, _)| name.to_string())
                    .collect(),
            }
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountRow {
    pub account: String,
    pub characters: Vec<String>,
    pub play_24h_ms: i64,
    pub play_7d_ms: i64,
    pub sessions_7d: u32,
    pub last_seen_ms: i64,
    pub first_seen_ms: i64,
    pub online: bool,
}

/// Accounts that played in the last `days`; online first, then most recent.
pub fn account_rows(sessions: &[Session], now_ms: i64, days: i64) -> Vec<AccountRow> {
    let since = now_ms - days * DAY_MS;
    let mut by_account: BTreeMap<String, Vec<&Session>> = BTreeMap::new();
    for s in sessions {
        by_account.entry(s.account_key()).or_default().push(s);
    }
    let mut rows: Vec<AccountRow> = by_account
        .into_iter()
        .filter_map(|(account, played)| {
            let mut recent: Vec<&Session> =
                played.iter().copied().filter(|s| s.overlap_ms(since, now_ms, now_ms) > 0).collect();
            if recent.is_empty() {
                return None;
            }
            recent.sort_by_key(|s| std::cmp::Reverse(s.end_or(now_ms)));
            let mut characters: Vec<String> = Vec::new();
            for s in &recent {
                if !characters.contains(&s.character) {
                    characters.push(s.character.clone());
                }
            }
            Some(AccountRow {
                account,
                characters,
                play_24h_ms: recent.iter().map(|s| s.overlap_ms(now_ms - DAY_MS, now_ms, now_ms)).sum(),
                play_7d_ms: recent.iter().map(|s| s.overlap_ms(since, now_ms, now_ms)).sum(),
                sessions_7d: recent.len() as u32,
                last_seen_ms: recent.iter().map(|s| s.end_or(now_ms)).max().unwrap_or(now_ms),
                first_seen_ms: played.iter().map(|s| s.start_ms).min().unwrap_or(now_ms),
                online: recent.iter().any(|s| s.end_ms.is_none()),
            })
        })
        .collect();
    rows.sort_by_key(|r| (!r.online, std::cmp::Reverse(r.last_seen_ms)));
    rows
}

/// Refused logins per reason, one count per day of `days`.
pub fn refusals(events: &[Event], days: &[i64], tz_offset_ms: i64) -> BTreeMap<String, Vec<u32>> {
    let mut out: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    for event in events.iter().filter(|e| e.kind == Kind::Refused) {
        let day = local_day(event.ts_ms, tz_offset_ms);
        if let Some(slot) = days.iter().position(|&d| d == day) {
            out.entry(event.detail.clone()).or_insert_with(|| vec![0; days.len()])[slot] += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests;
