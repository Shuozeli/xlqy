//! One FlatBuffers `Report` (`schema/ops/player_dashboard.fbs`) from the
//! history: everything the page shows, computed at request time.

use std::collections::{BTreeSet, HashMap};

use flatbuffers::{FlatBufferBuilder, WIPOffset};

use crate::activity::{self as act, End, Event, Kind, Session, DAY_MS};
use crate::fbs::xlqy::ops::dashboard as fb;
use crate::store::Character;

/// Most recent sessions sent to the page.
const MAX_SESSIONS: usize = 300;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Status {
    pub ingest_ok_ms: Option<i64>,
    pub snapshot_ms: Option<i64>,
    pub last_attempt_ms: Option<i64>,
    pub last_error: String,
    pub collecting: bool,
    pub interval_secs: u32,
}

pub struct Inputs<'a> {
    pub events: &'a [Event],
    pub characters: &'a [Character],
    pub accounts_total: Option<i64>,
    pub status: &'a Status,
    pub now_ms: i64,
    pub tz_offset_minutes: i32,
    /// Days of the daily charts (at most; fewer when the history is shorter).
    pub chart_days: i64,
}

pub fn encode(inputs: &Inputs) -> Vec<u8> {
    let now = inputs.now_ms;
    let tz = i64::from(inputs.tz_offset_minutes) * 60_000;

    let mut by_name: HashMap<&str, &Character> = HashMap::new();
    for c in inputs.characters {
        // A live character wins over a deleted one with the same name.
        if by_name.get(c.name.as_str()).is_none_or(|old| old.deleted) {
            by_name.insert(&c.name, c);
        }
    }
    let known: HashMap<String, String> = by_name.values().map(|c| (c.name.clone(), c.account.clone())).collect();
    let accounts = act::infer_accounts(inputs.events, &known);
    let sessions = act::build_sessions(inputs.events, &accounts);

    let history_start = inputs.events.first().map(|e| e.ts_ms);
    let today = act::local_day(now, tz);
    let first_day = history_start.map_or(today, |h| act::local_day(h, tz)).max(today - inputs.chart_days + 1);
    let days: Vec<i64> = (first_day..=today).collect();
    let figures = act::daily(&sessions, &days, tz, now);
    let week = act::account_rows(&sessions, now, 7);
    let new_7d: BTreeSet<&String> =
        figures.iter().filter(|d| d.day > today - 7).flat_map(|d| d.new_characters.iter()).collect();
    let active = |back: usize| figures.len().checked_sub(back + 1).map_or(0, |i| figures[i].accounts.len() as u32);

    let (window_start, window_end) = (now - 2 * DAY_MS, now);
    let all: Vec<&Session> = sessions.iter().collect();
    let points = act::concurrency(&all, window_start, window_end, now);
    let (peak, peak_at) = act::peak(&all, window_start, window_end, now);
    let mut recent: Vec<&Session> = sessions.iter().filter(|s| s.end_or(now) > window_start).collect();
    recent.sort_by_key(|s| std::cmp::Reverse(s.start_ms));
    recent.truncate(MAX_SESSIONS);
    let online: Vec<&Session> = sessions.iter().filter(|s| s.end_ms.is_none()).collect();
    let refusal_days: Vec<i64> = days[days.len().saturating_sub(7)..].iter().map(|&d| act::day_start_ms(d, tz)).collect();
    let refusals = act::refusals(inputs.events, &days[days.len().saturating_sub(7)..], tz);

    let mut fbb = FlatBufferBuilder::with_capacity(16 * 1024);
    let characters: Vec<_> = inputs.characters.iter().map(|c| character(&mut fbb, c)).collect();
    let characters = fbb.create_vector(&characters);
    let online: Vec<_> = online.iter().map(|s| session(&mut fbb, s)).collect();
    let online = fbb.create_vector(&online);
    let day_tables: Vec<_> = figures
        .iter()
        .map(|d| {
            let new_characters = strings(&mut fbb, &d.new_characters);
            fb::Day::create(&mut fbb, &fb::DayArgs {
                start_ms: d.start_ms,
                active_accounts: d.accounts.len() as u32,
                active_characters: d.characters.len() as u32,
                play_ms: d.play_ms,
                peak: d.peak,
                new_characters: Some(new_characters),
            })
        })
        .collect();
    let day_tables = fbb.create_vector(&day_tables);
    let points: Vec<fb::ConcurrencyPoint> = points.iter().map(|&(at, n)| fb::ConcurrencyPoint::new(at, n)).collect();
    let points = fbb.create_vector(&points);
    let account_tables: Vec<_> = week
        .iter()
        .map(|a| {
            let account = fbb.create_string(&a.account);
            let names = strings(&mut fbb, &a.characters);
            fb::Account::create(&mut fbb, &fb::AccountArgs {
                account: Some(account),
                characters: Some(names),
                play_24h_ms: a.play_24h_ms,
                play_7d_ms: a.play_7d_ms,
                sessions_7d: a.sessions_7d,
                last_seen_ms: a.last_seen_ms,
                first_seen_ms: a.first_seen_ms,
                online: a.online,
            })
        })
        .collect();
    let account_tables = fbb.create_vector(&account_tables);
    let session_tables: Vec<_> = recent.iter().map(|s| session(&mut fbb, s)).collect();
    let session_tables = fbb.create_vector(&session_tables);
    let refusal_day_vector = fbb.create_vector(&refusal_days);
    let refusal_tables: Vec<_> = refusals
        .iter()
        .map(|(reason, counts)| {
            let reason = fbb.create_string(reason);
            let counts = fbb.create_vector(counts);
            fb::Refusal::create(&mut fbb, &fb::RefusalArgs { reason: Some(reason), counts: Some(counts) })
        })
        .collect();
    let refusal_tables = fbb.create_vector(&refusal_tables);
    let last_error = fbb.create_string(&inputs.status.last_error);
    let status = fb::CollectStatus::create(&mut fbb, &fb::CollectStatusArgs {
        ingest_ok_ms: inputs.status.ingest_ok_ms.unwrap_or(-1),
        snapshot_ms: inputs.status.snapshot_ms.unwrap_or(-1),
        last_attempt_ms: inputs.status.last_attempt_ms.unwrap_or(-1),
        last_error: Some(last_error),
        collecting: inputs.status.collecting,
        interval_secs: inputs.status.interval_secs,
    });
    let report = fb::Report::create(&mut fbb, &fb::ReportArgs {
        generated_ms: now,
        tz_offset_minutes: inputs.tz_offset_minutes,
        history_start_ms: history_start.unwrap_or(-1),
        last_event_ms: inputs.events.last().map_or(-1, |e| e.ts_ms),
        status: Some(status),
        accounts_total: inputs.accounts_total.map_or(-1, |n| n as i32),
        characters_total: inputs.characters.iter().filter(|c| !c.deleted).count() as u32,
        characters: Some(characters),
        online: Some(online),
        active_today: active(0),
        active_yesterday: active(1),
        active_7d: week.len() as u32,
        new_characters_7d: new_7d.len() as u32,
        days: Some(day_tables),
        concurrency_start_ms: window_start,
        concurrency_end_ms: window_end,
        concurrency: Some(points),
        peak_48h: peak,
        peak_48h_at_ms: peak_at.unwrap_or(-1),
        accounts: Some(account_tables),
        sessions: Some(session_tables),
        refusal_days: Some(refusal_day_vector),
        refusals: Some(refusal_tables),
    });
    fbb.finish(report, Some(fb::REPORT_IDENTIFIER));
    fbb.finished_data().to_vec()
}

type Strings<'a> = WIPOffset<flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<&'a str>>>;

fn strings<'a>(fbb: &mut FlatBufferBuilder<'a>, values: &[String]) -> Strings<'a> {
    let offsets: Vec<_> = values.iter().map(|v| fbb.create_string(v)).collect();
    fbb.create_vector(&offsets)
}

fn character<'a>(fbb: &mut FlatBufferBuilder<'a>, c: &Character) -> WIPOffset<fb::CharacterInfo<'a>> {
    let name = fbb.create_string(&c.name);
    let account = fbb.create_string(&c.account);
    let profession = fbb.create_string(&c.profession);
    let asc_class = fbb.create_string(&c.asc_class);
    fb::CharacterInfo::create(fbb, &fb::CharacterInfoArgs {
        name: Some(name),
        account: Some(account),
        level: c.level.map_or(-1, |l| l as i32),
        profession: Some(profession),
        asc_class: Some(asc_class),
        deleted: c.deleted,
        online_secs: c.online_secs.unwrap_or(-1),
    })
}

fn session<'a>(fbb: &mut FlatBufferBuilder<'a>, s: &Session) -> WIPOffset<fb::Session<'a>> {
    let character = fbb.create_string(&s.character);
    let account = fbb.create_string(&s.account);
    let maps = strings(fbb, &s.maps);
    fb::Session::create(fbb, &fb::SessionArgs {
        character: Some(character),
        account: Some(account),
        start_ms: s.start_ms,
        end_ms: s.end_ms.unwrap_or(-1),
        end: session_end(s.end),
        maps: Some(maps),
    })
}

fn session_end(end: End) -> fb::SessionEnd {
    match end {
        End::Online => fb::SessionEnd::Online,
        End::Server => fb::SessionEnd::Server,
        End::Switch => fb::SessionEnd::Switch,
        End::By(Kind::Save) => fb::SessionEnd::Save,
        End::By(Kind::Takeover) => fb::SessionEnd::Takeover,
        End::By(Kind::RestartSave) => fb::SessionEnd::RestartSave,
        End::By(Kind::TrustEnd) => fb::SessionEnd::TrustEnd,
        End::By(_) => fb::SessionEnd::Leave,
    }
}

#[cfg(test)]
mod tests;
