//! FlatBuffers bodies (`schema/ops/player_dashboard.fbs`) from the history:
//! the `Report` the page shows, one character's `PlayerDetail`, and the
//! players' feedback.

use std::collections::{BTreeSet, HashMap};

use flatbuffers::{FlatBufferBuilder, WIPOffset};

use crate::act::Presence;
use crate::activity::{self as act, End, Event, Kind, Session, DAY_MS};
use crate::fbs::xlqy::ops::dashboard as fb;
use crate::feedback::{triage_of, Inbox, State, Triage};
use crate::logbook::{self, Activity, Doing};
use crate::store::{Character, LogEntry, StatePoint};

/// Most recent sessions sent to the page.
const MAX_SESSIONS: usize = 300;
/// Newest entries listed on each online player's card.
const CARD_ENTRIES: usize = 6;
/// File identifier of a `PlayerDetail` (the schema's root is `Report`).
pub const DETAIL_IDENTIFIER: &str = "XPDP";
pub const FEEDBACK_LIST_IDENTIFIER: &str = "XPDF";
pub const SET_FEEDBACK_IDENTIFIER: &str = "XPDT";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Status {
    pub following: bool,
    pub follow_since_ms: Option<i64>,
    pub last_line_ms: Option<i64>,
    pub poll_ok_ms: Option<i64>,
    pub poll_secs: u32,
    pub last_attempt_ms: Option<i64>,
    /// Why the journal follow last stopped (cleared when it reconnects).
    pub follow_error: String,
    /// Why the last save poll failed (empty when it worked).
    pub poll_error: String,
    /// Why the last read of the 日志 failed (empty when it worked).
    pub log_error: String,
}

impl Status {
    /// The errors, for the page.
    pub fn last_error(&self) -> String {
        let mut parts = Vec::new();
        if !self.follow_error.is_empty() {
            parts.push(format!("live log: {}", self.follow_error));
        }
        if !self.poll_error.is_empty() {
            parts.push(format!("save poll: {}", self.poll_error));
        }
        if !self.log_error.is_empty() {
            parts.push(format!("日志: {}", self.log_error));
        }
        parts.join("; ")
    }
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
    pub version: u64,
    /// 日志 entries of the last day, oldest first.
    pub recent_entries: &'a [LogEntry],
    /// State points of the last day, oldest first.
    pub recent_points: &'a [(String, String, StatePoint)],
    /// The newest entries of every character, newest first.
    pub feed: &'a [LogEntry],
    /// Presence lines of the last minutes, oldest first.
    pub presence: &'a [Presence],
    pub feedback: FeedbackStatus,
}

/// Characters by name; a live character wins over a deleted one.
pub fn by_name(characters: &[Character]) -> HashMap<&str, &Character> {
    let mut by_name: HashMap<&str, &Character> = HashMap::new();
    for c in characters {
        if by_name.get(c.name.as_str()).is_none_or(|old| old.deleted) {
            by_name.insert(&c.name, c);
        }
    }
    by_name
}

/// Sessions of the whole history, accounts filled in from the characters.
pub fn sessions(events: &[Event], characters: &[Character]) -> Vec<Session> {
    let known: HashMap<String, String> =
        by_name(characters).values().map(|c| (c.name.clone(), c.account.clone())).collect();
    let accounts = act::infer_accounts(events, &known);
    act::build_sessions(events, &accounts)
}

/// An online character as the page shows it.
pub struct Online<'a> {
    pub session: &'a Session,
    pub activity: Activity,
    pub rates: logbook::Rates,
    /// Newest first.
    pub recent: Vec<&'a LogEntry>,
    /// The latest presence line, its commands those of the last minute.
    pub live: Option<Presence>,
}

/// Presence lines count toward "what it is doing" for this long.
const LIVE_COMMANDS_MS: i64 = 60_000;
/// A presence line older than this no longer says the character is dead.
const LIVE_STALE_MS: i64 = 2 * 60_000;

/// When the character's saved map or position last changed at or after
/// `since_ms`: a point counts when it differs from the one before it.
fn moved_ms(points: &[&StatePoint], since_ms: i64) -> Option<i64> {
    let mut moved = None;
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if b.at_ms >= since_ms && (a.map != b.map || a.x != b.x || a.y != b.y) {
            moved = Some(b.at_ms);
        }
    }
    moved
}

/// What the page shows of one online session. `entries`, `points` and
/// `presence` may hold other characters too.
pub fn online<'a>(
    session: &'a Session,
    character: Option<&Character>,
    entries: &'a [LogEntry],
    points: &[(String, String, StatePoint)],
    presence: &[Presence],
    now: i64,
) -> Online<'a> {
    let account = character.map_or(session.account.as_str(), |c| c.account.as_str());
    let mine: Vec<&LogEntry> =
        entries.iter().filter(|e| e.character == session.character && e.account == account).collect();
    let in_session: Vec<&LogEntry> = mine.iter().copied().filter(|e| e.at_ms >= session.start_ms).collect();
    let my_points: Vec<&StatePoint> =
        points.iter().filter(|(a, n, _)| a == account && n == &session.character).map(|(_, _, p)| p).collect();
    let lines: Vec<&Presence> =
        presence.iter().filter(|p| p.character == session.character && p.ts_ms >= session.start_ms).collect();
    let mut commands = std::collections::BTreeMap::new();
    for p in lines.iter().filter(|p| now - p.ts_ms <= LIVE_COMMANDS_MS) {
        for (name, n) in crate::act::commands(&p.commands) {
            *commands.entry(name).or_insert(0) += n;
        }
    }
    let live = lines.last().map(|p| Presence {
        commands: commands.iter().map(|(name, n)| format!("{name}:{n}")).collect::<Vec<_>>().join(","),
        ..(*p).clone()
    });
    let walked = lines
        .windows(2)
        .filter(|w| (&w[0].map, w[0].x, w[0].y) != (&w[1].map, w[1].x, w[1].y))
        .map(|w| w[1].ts_ms)
        .last();
    let moved = moved_ms(&my_points, session.start_ms).max(walked);
    let recent = logbook::Recent {
        dead: live.as_ref().is_some_and(|p| p.dead && now - p.ts_ms <= LIVE_STALE_MS),
        commands,
        map: live.as_ref().map(|p| p.map.clone()).unwrap_or_default(),
    };
    Online {
        session,
        activity: logbook::activity(character, &in_session, moved, &recent, now),
        rates: logbook::rates(&mine, now),
        recent: in_session.iter().rev().take(CARD_ENTRIES).copied().collect(),
        live,
    }
}

pub fn encode(inputs: &Inputs) -> Vec<u8> {
    let now = inputs.now_ms;
    let tz = i64::from(inputs.tz_offset_minutes) * 60_000;

    let by_name = by_name(inputs.characters);
    let sessions = sessions(inputs.events, inputs.characters);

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
    let online_sessions: Vec<&Session> = sessions.iter().filter(|s| s.end_ms.is_none()).collect();
    let online_players: Vec<Online> = online_sessions
        .iter()
        .map(|s| {
            let character = by_name.get(s.character.as_str()).copied();
            online(s, character, inputs.recent_entries, inputs.recent_points, inputs.presence, now)
        })
        .collect();
    let refusal_days: Vec<i64> = days[days.len().saturating_sub(7)..].iter().map(|&d| act::day_start_ms(d, tz)).collect();
    let refusals = act::refusals(inputs.events, &days[days.len().saturating_sub(7)..], tz);

    let mut fbb = FlatBufferBuilder::with_capacity(64 * 1024);
    let characters: Vec<_> = inputs.characters.iter().map(|c| character(&mut fbb, c)).collect();
    let characters = fbb.create_vector(&characters);
    let online: Vec<_> = online_sessions.iter().map(|s| session(&mut fbb, s)).collect();
    let online = fbb.create_vector(&online);
    let online_players: Vec<_> = online_players.iter().map(|o| online_player(&mut fbb, o)).collect();
    let online_players = fbb.create_vector(&online_players);
    let feed: Vec<_> = inputs.feed.iter().map(|e| log_entry(&mut fbb, e)).collect();
    let feed = fbb.create_vector(&feed);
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
    let status = status(&mut fbb, inputs.status);
    let feedback = feedback_status(&mut fbb, &inputs.feedback);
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
        version: inputs.version,
        online_players: Some(online_players),
        feed: Some(feed),
        feedback: Some(feedback),
    });
    fbb.finish(report, Some(fb::REPORT_IDENTIFIER));
    fbb.finished_data().to_vec()
}

pub struct DetailInputs<'a> {
    pub now_ms: i64,
    pub character: &'a Character,
    pub online: Option<Online<'a>>,
    /// One page of entries, newest first.
    pub entries: &'a [LogEntry],
    pub next_before_ms: i64,
    /// This character's sessions, newest first.
    pub sessions: &'a [&'a Session],
    pub play_7d_ms: i64,
    pub window_days: u32,
    /// The window's entries, oldest first.
    pub window_entries: &'a [LogEntry],
    /// The window's state points, oldest first.
    pub trail: &'a [StatePoint],
}

pub fn encode_detail(inputs: &DetailInputs) -> Vec<u8> {
    let tally = logbook::tally(inputs.window_entries);
    let mut fbb = FlatBufferBuilder::with_capacity(64 * 1024);
    let character = character(&mut fbb, inputs.character);
    let online = inputs.online.as_ref().map(|o| online_player(&mut fbb, o));
    let entries: Vec<_> = inputs.entries.iter().map(|e| log_entry(&mut fbb, e)).collect();
    let entries = fbb.create_vector(&entries);
    let sessions: Vec<_> = inputs.sessions.iter().map(|s| session(&mut fbb, s)).collect();
    let sessions = fbb.create_vector(&sessions);
    let kills: Vec<_> = tally.kills.iter().map(|(name, n, exp)| name_count(&mut fbb, name, *n, *exp)).collect();
    let kills = fbb.create_vector(&kills);
    let items: Vec<_> = tally.items.iter().map(|(name, n)| name_count(&mut fbb, name, *n, 0)).collect();
    let items = fbb.create_vector(&items);
    let levels: Vec<_> = tally
        .levels
        .iter()
        .map(|&(at, level)| {
            let point = StatePoint { at_ms: at, level: Some(level), ..StatePoint::default() };
            state_point(&mut fbb, &point)
        })
        .collect();
    let levels = fbb.create_vector(&levels);
    let trail: Vec<_> = inputs.trail.iter().map(|p| state_point(&mut fbb, p)).collect();
    let trail = fbb.create_vector(&trail);
    let detail = fb::PlayerDetail::create(&mut fbb, &fb::PlayerDetailArgs {
        generated_ms: inputs.now_ms,
        character: Some(character),
        online,
        entries: Some(entries),
        next_before_ms: inputs.next_before_ms.max(0) as u64,
        sessions: Some(sessions),
        play_7d_ms: inputs.play_7d_ms,
        window_days: inputs.window_days,
        kills: Some(kills),
        items: Some(items),
        gold_in: tally.gold_in,
        gold_out: tally.gold_out,
        levels: Some(levels),
        trail: Some(trail),
    });
    fbb.finish(detail, Some(DETAIL_IDENTIFIER));
    fbb.finished_data().to_vec()
}

/// The page's signal to fetch the feedback again, and the tab's number.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FeedbackStatus {
    pub version: u64,
    pub new_count: u32,
    pub read_ok_ms: Option<i64>,
    pub no_file: bool,
    pub error: String,
}

impl FeedbackStatus {
    pub fn of(inbox: &Inbox, triage: &HashMap<i64, Triage>) -> FeedbackStatus {
        let is_new = |r: &&crate::feedback::Report| triage_of(r, triage).is_none_or(|t| t.state == State::New);
        FeedbackStatus {
            version: inbox.version,
            new_count: inbox.reports.iter().filter(is_new).count() as u32,
            read_ok_ms: inbox.read_ok_ms,
            no_file: inbox.no_file,
            error: inbox.error.clone(),
        }
    }
}

fn feedback_status<'a>(fbb: &mut FlatBufferBuilder<'a>, s: &FeedbackStatus) -> WIPOffset<fb::FeedbackStatus<'a>> {
    let last_error = fbb.create_string(&s.error);
    fb::FeedbackStatus::create(fbb, &fb::FeedbackStatusArgs {
        version: s.version,
        new_count: s.new_count,
        read_ok_ms: opt(s.read_ok_ms),
        no_file: s.no_file,
        last_error: Some(last_error),
    })
}

pub fn encode_feedback(inbox: &Inbox, triage: &HashMap<i64, Triage>) -> Vec<u8> {
    let mut fbb = FlatBufferBuilder::with_capacity(64 * 1024);
    let untouched = Triage { changed_ms: -1, ..Triage::default() };
    let items: Vec<_> = inbox
        .reports
        .iter()
        .map(|r| {
            let t = triage_of(r, triage).unwrap_or(&untouched);
            let source = fbb.create_string(r.source);
            let account = fbb.create_string(&r.account);
            let character = fbb.create_string(&r.character);
            let map = fbb.create_string(&r.map);
            let text = fbb.create_string(&r.text);
            let details = fbb.create_string(&r.details);
            let note = fbb.create_string(&t.note);
            fb::FeedbackItem::create(&mut fbb, &fb::FeedbackItemArgs {
                source: Some(source),
                id: r.id.max(0) as u64,
                at_ms: r.at_ms,
                account: Some(account),
                character: Some(character),
                level: opt32(Some(r.level)),
                map: Some(map),
                x: opt32(Some(r.x)),
                y: opt32(Some(r.y)),
                text: Some(text),
                details: Some(details),
                state: feedback_state(t.state),
                note: Some(note),
                changed_ms: t.changed_ms,
            })
        })
        .collect();
    let items = fbb.create_vector(&items);
    let list = fb::FeedbackList::create(&mut fbb, &fb::FeedbackListArgs {
        version: inbox.version,
        total: inbox.total.max(0) as u32,
        items: Some(items),
    });
    fbb.finish(list, Some(FEEDBACK_LIST_IDENTIFIER));
    fbb.finished_data().to_vec()
}

fn feedback_state(state: State) -> fb::FeedbackState {
    match state {
        State::New => fb::FeedbackState::New,
        State::Investigating => fb::FeedbackState::Investigating,
        State::Fixed => fb::FeedbackState::Fixed,
        State::NotABug => fb::FeedbackState::NotABug,
        State::Duplicate => fb::FeedbackState::Duplicate,
    }
}

/// The body of `POST /api/feedback`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetFeedback {
    pub source: String,
    pub id: i64,
    pub state: State,
    pub note: String,
}

/// `None` for anything but a `SetFeedback` with a known state.
pub fn decode_set_feedback(bytes: &[u8]) -> Option<SetFeedback> {
    if bytes.len() < 8 || !flatbuffers::buffer_has_identifier(bytes, SET_FEEDBACK_IDENTIFIER, false) {
        return None;
    }
    let set = flatbuffers::root::<fb::SetFeedback>(bytes).ok()?;
    let state = match set.state() {
        fb::FeedbackState::New => State::New,
        fb::FeedbackState::Investigating => State::Investigating,
        fb::FeedbackState::Fixed => State::Fixed,
        fb::FeedbackState::NotABug => State::NotABug,
        fb::FeedbackState::Duplicate => State::Duplicate,
        _ => return None,
    };
    Some(SetFeedback {
        source: set.source()?.to_string(),
        id: i64::try_from(set.id()).ok()?,
        state,
        note: set.note().unwrap_or_default().trim().to_string(),
    })
}

type Strings<'a> = WIPOffset<flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<&'a str>>>;

fn strings<'a>(fbb: &mut FlatBufferBuilder<'a>, values: &[String]) -> Strings<'a> {
    let offsets: Vec<_> = values.iter().map(|v| fbb.create_string(v)).collect();
    fbb.create_vector(&offsets)
}

fn status<'a>(fbb: &mut FlatBufferBuilder<'a>, s: &Status) -> WIPOffset<fb::CollectStatus<'a>> {
    let last_error = fbb.create_string(&s.last_error());
    fb::CollectStatus::create(fbb, &fb::CollectStatusArgs {
        following: s.following,
        follow_since_ms: opt(s.follow_since_ms),
        last_line_ms: opt(s.last_line_ms),
        poll_ok_ms: opt(s.poll_ok_ms),
        poll_secs: s.poll_secs,
        last_attempt_ms: opt(s.last_attempt_ms),
        last_error: Some(last_error),
    })
}

fn opt(value: Option<i64>) -> i64 {
    value.unwrap_or(-1)
}

fn opt32(value: Option<i64>) -> i32 {
    value.map_or(-1, |v| v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32)
}

fn character<'a>(fbb: &mut FlatBufferBuilder<'a>, c: &Character) -> WIPOffset<fb::CharacterInfo<'a>> {
    let name = fbb.create_string(&c.name);
    let account = fbb.create_string(&c.account);
    let profession = fbb.create_string(&c.profession);
    let asc_class = fbb.create_string(&c.asc_class);
    let map = fbb.create_string(&c.map);
    let guild = fbb.create_string(&c.guild);
    fb::CharacterInfo::create(fbb, &fb::CharacterInfoArgs {
        name: Some(name),
        account: Some(account),
        level: opt32(c.level),
        profession: Some(profession),
        asc_class: Some(asc_class),
        deleted: c.deleted,
        online_secs: opt(c.online_secs),
        saved_ms: opt(c.saved_at_ms),
        map: Some(map),
        x: opt32(c.x),
        y: opt32(c.y),
        gold: opt(c.gold),
        exp: opt(c.exp),
        vending: c.vending,
        guild: Some(guild),
    })
}

fn log_entry<'a>(fbb: &mut FlatBufferBuilder<'a>, e: &LogEntry) -> WIPOffset<fb::LogEntry<'a>> {
    let character = fbb.create_string(&e.character);
    let account = fbb.create_string(&e.account);
    let category = fbb.create_string(&e.category);
    let kind = fbb.create_string(&e.kind);
    let text = fbb.create_string(&logbook::text(e));
    let subject = fbb.create_string(&e.subject);
    let place = fbb.create_string(&e.place);
    fb::LogEntry::create(fbb, &fb::LogEntryArgs {
        character: Some(character),
        account: Some(account),
        seq: e.seq.max(0) as u64,
        at_ms: e.at_ms,
        category: Some(category),
        kind: Some(kind),
        text: Some(text),
        subject: Some(subject),
        place: Some(place),
        quantity: e.quantity,
        gold_delta: e.gold_delta,
    })
}

fn doing(d: Doing) -> fb::Doing {
    match d {
        Doing::Idle => fb::Doing::Idle,
        Doing::Auto => fb::Doing::Auto,
        Doing::Fighting => fb::Doing::Fighting,
        Doing::Questing => fb::Doing::Questing,
        Doing::Trading => fb::Doing::Trading,
        Doing::Upgrading => fb::Doing::Upgrading,
        Doing::Vending => fb::Doing::Vending,
        Doing::Dead => fb::Doing::Dead,
        Doing::Moving => fb::Doing::Moving,
    }
}

fn online_player<'a>(fbb: &mut FlatBufferBuilder<'a>, o: &Online) -> WIPOffset<fb::OnlinePlayer<'a>> {
    let session = session(fbb, o.session);
    let detail = fbb.create_string(&o.activity.detail);
    let recent: Vec<_> = o.recent.iter().map(|e| log_entry(fbb, e)).collect();
    let recent = fbb.create_vector(&recent);
    let live = o.live.as_ref().map(|p| live(fbb, p));
    fb::OnlinePlayer::create(fbb, &fb::OnlinePlayerArgs {
        session: Some(session),
        doing: doing(o.activity.doing),
        doing_detail: Some(detail),
        since_ms: opt(o.activity.since_ms),
        kills_10m: o.rates.kills_10m,
        kills_1h: o.rates.kills_1h,
        exp_1h: o.rates.exp_1h,
        gold_1h: o.rates.gold_1h,
        last_entry_ms: opt(o.rates.last_entry_ms),
        recent: Some(recent),
        live,
    })
}

fn live<'a>(fbb: &mut FlatBufferBuilder<'a>, p: &Presence) -> WIPOffset<fb::Live<'a>> {
    let map = fbb.create_string(&p.map);
    let commands = fbb.create_string(&p.commands);
    fb::Live::create(fbb, &fb::LiveArgs {
        at_ms: p.ts_ms,
        map: Some(map),
        x: opt32(p.x),
        y: opt32(p.y),
        level: opt32(p.level),
        life: opt32(p.life),
        life_max: opt32(p.life_max),
        mana: opt32(p.mana),
        mana_max: opt32(p.mana_max),
        dead: p.dead,
        commands: Some(commands),
    })
}


fn name_count<'a>(fbb: &mut FlatBufferBuilder<'a>, name: &str, count: i64, total: i64) -> WIPOffset<fb::NameCount<'a>> {
    let name = fbb.create_string(name);
    fb::NameCount::create(fbb, &fb::NameCountArgs { name: Some(name), count, total })
}

fn state_point<'a>(fbb: &mut FlatBufferBuilder<'a>, p: &StatePoint) -> WIPOffset<fb::StatePoint<'a>> {
    let map = fbb.create_string(&p.map);
    fb::StatePoint::create(fbb, &fb::StatePointArgs {
        at_ms: p.at_ms,
        level: opt32(p.level),
        exp: opt(p.exp),
        gold: opt(p.gold),
        map: Some(map),
        x: opt32(p.x),
        y: opt32(p.y),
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
