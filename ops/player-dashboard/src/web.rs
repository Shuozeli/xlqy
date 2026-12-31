//! HTTP: the page (built by `web/`, Vite + React + Mantine), its data, and
//! the collection loops.
//!
//! * `GET /api/live` → a WebSocket that sends a FlatBuffers `Report` as one
//!   binary frame at once, again whenever the history changes (at most every
//!   `PUSH_DEBOUNCE`), and every `PUSH_EVERY` regardless. It never sends text.
//! * `GET /api/report` → one `Report` (`application/x-flatbuffers`).
//! * `POST /api/refresh` → read the save, the 日志 and the feedback now (at most
//!   once per `MIN_REFRESH_GAP`), then the report.
//! * `GET /api/player/<account>/<name>?before=<ms>&category=<c>` → one
//!   character's `PlayerDetail`: a page of its 日志, its sessions and the
//!   figures of the last `DETAIL_DAYS` days.
//! * `GET /api/feedback` → the players' 问题反馈 as a `FeedbackList`. Every
//!   report says when it changed (`FeedbackStatus.version`), so it travels
//!   only when somebody looks at it.
//! * `POST /api/feedback` with a `SetFeedback` → stores the state and note of
//!   one report in the dashboard's own file, then the list.
//! * `GET /` and `GET /<file>` → the built page. Only its own file types are
//!   served (html, js, css, svg, png, ico, woff2): never JSON, never a path
//!   outside the web directory.
//!
//! Bind it to a private network address only: the data names accounts and
//! characters. The WebSocket and the feedback POST also refuse pages of
//! another origin.

use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::Result;
use axum::body::{Body, Bytes};
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{DefaultBodyLimit, Path as UrlPath, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, Response, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::Router;
use serde::Deserialize;
use tokio::sync::watch;

use crate::activity::{Session, DAY_MS};
use crate::collect::{self, Ssh};
use crate::event_log;
use crate::feedback::{self, Inbox, Triage};
use crate::report::{self, FeedbackStatus, SetFeedback, Status};
use crate::store::{LogEntry, Store};

pub const REPORT_TYPE: &str = "application/x-flatbuffers";
const MIN_REFRESH_GAP: Duration = Duration::from_secs(5);
const PUSH_DEBOUNCE: Duration = Duration::from_millis(500);
const PUSH_EVERY: Duration = Duration::from_secs(30);
/// A full poll (which also forgets deleted characters) every this often.
const FULL_POLL_EVERY: Duration = Duration::from_secs(300);
const FOLLOW_RETRY_MIN: Duration = Duration::from_secs(5);
const FOLLOW_RETRY_MAX: Duration = Duration::from_secs(120);
/// Entries of the activity feed.
const FEED: usize = 200;
const DETAIL_DAYS: i64 = 7;
const DETAIL_PAGE: usize = 200;
const DETAIL_PAGE_MAX: usize = 1000;
/// Presence lines the report looks at.
const PRESENCE_WINDOW_MS: i64 = 15 * 60_000;
/// Presence lines are kept this long.
const PRESENCE_DAYS: i64 = 30;
/// Longest body of a POST: a note of `MAX_NOTE_CHARS` fits several times.
const MAX_BODY: usize = 8 * 1024;
const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; \
connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'";

/// Where and how to collect; `None` in tests and for a read-only viewer.
pub struct Collector {
    pub remote: Ssh,
    pub source: String,
    pub unit: String,
    pub save: collect::Save,
    /// The players' `feedback.sqlite3` on the host.
    pub feedback: String,
}

pub struct App {
    pub store: Mutex<Store>,
    pub status: Mutex<Status>,
    /// Lock it before `store` when both are needed.
    pub feedback: Mutex<Inbox>,
    pub web_dir: PathBuf,
    pub tz_offset_minutes: i32,
    pub chart_days: i64,
    pub collector: Option<Collector>,
    /// One save poll at a time.
    pub polling: tokio::sync::Mutex<()>,
    /// One 日志 read at a time; whether the next one must ask for every
    /// character, because the last such read did not get through.
    pub reading_log: tokio::sync::Mutex<bool>,
    /// One feedback read at a time.
    pub reading_feedback: tokio::sync::Mutex<()>,
    /// Grows whenever the history changes; the live sockets watch it.
    pub version: watch::Sender<u64>,
}

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

impl App {
    pub fn new(store: Store, web_dir: PathBuf, tz_offset_minutes: i32, chart_days: i64, collector: Option<Collector>, poll_secs: u32) -> Result<App> {
        let status = Status {
            poll_ok_ms: store.meta_ms("poll_ok_ms")?,
            last_attempt_ms: store.meta_ms("last_attempt_ms")?,
            poll_error: store.meta("poll_error")?.unwrap_or_default(),
            poll_secs,
            ..Status::default()
        };
        Ok(App {
            store: Mutex::new(store),
            status: Mutex::new(status),
            feedback: Mutex::default(),
            web_dir,
            tz_offset_minutes,
            chart_days,
            collector,
            polling: tokio::sync::Mutex::new(()),
            reading_log: tokio::sync::Mutex::new(true),
            reading_feedback: tokio::sync::Mutex::new(()),
            version: watch::channel(0).0,
        })
    }

    /// Tells the live sockets that the history changed.
    pub fn bump(&self) {
        self.version.send_modify(|v| *v += 1);
    }

    pub fn report(&self, now_ms: i64) -> Result<Vec<u8>> {
        let since = now_ms - DAY_MS;
        let (events, characters, accounts_total, recent_entries, recent_points, feed, presence) = {
            let store = self.store.lock().unwrap();
            (
                store.events()?,
                store.characters()?,
                store.meta("accounts_total")?.and_then(|v| v.parse().ok()),
                store.entries_since(since)?,
                store.points_since(since)?,
                store.latest_entries(FEED)?,
                store.presence_since(now_ms - PRESENCE_WINDOW_MS)?,
            )
        };
        let status = self.status.lock().unwrap().clone();
        let feedback = {
            let inbox = self.feedback.lock().unwrap();
            FeedbackStatus::of(&inbox, &self.store.lock().unwrap().triage(feedback::GAME)?)
        };
        Ok(report::encode(&report::Inputs {
            events: &events,
            characters: &characters,
            accounts_total,
            status: &status,
            now_ms,
            tz_offset_minutes: self.tz_offset_minutes,
            chart_days: self.chart_days,
            version: *self.version.borrow(),
            recent_entries: &recent_entries,
            recent_points: &recent_points,
            feed: &feed,
            presence: &presence,
            feedback,
        }))
    }

    /// One character's detail, or `None` when the save never had it.
    pub fn detail(
        &self,
        account: &str,
        name: &str,
        before_ms: i64,
        category: Option<&str>,
        limit: usize,
        now: i64,
    ) -> Result<Option<Vec<u8>>> {
        let window_start = now - DETAIL_DAYS * DAY_MS;
        let store = self.store.lock().unwrap();
        let Some(character) = store.character(account, name)? else { return Ok(None) };
        let mut entries = store.character_entries(account, name, before_ms, category, limit + 1)?;
        let next_before_ms = cut_page(&mut entries, limit);
        let window_entries = store.character_entries_since(account, name, window_start)?;
        let trail = store.state_points(account, name, window_start)?;
        let recent_entries = store.character_entries_since(account, name, now - DAY_MS)?;
        let recent_points = store.points_since(now - DAY_MS)?;
        let presence = store.presence_since(now - PRESENCE_WINDOW_MS)?;
        let (events, characters) = (store.events()?, store.characters()?);
        drop(store);
        let sessions = report::sessions(&events, &characters);
        let mine: Vec<&Session> = sessions
            .iter()
            .rev()
            .filter(|s| s.character == name && (s.account == account || s.account.is_empty()))
            .filter(|s| s.end_or(now) > now - 30 * DAY_MS)
            .collect();
        let play_7d_ms = mine.iter().map(|s| s.overlap_ms(now - 7 * DAY_MS, now, now)).sum();
        let online = mine
            .iter()
            .find(|s| s.end_ms.is_none())
            .map(|s| report::online(s, Some(&character), &recent_entries, &recent_points, &presence, now));
        Ok(Some(report::encode_detail(&report::DetailInputs {
            now_ms: now,
            character: &character,
            online,
            entries: &entries,
            next_before_ms,
            sessions: &mine,
            play_7d_ms,
            window_days: DETAIL_DAYS as u32,
            window_entries: &window_entries,
            trail: &trail,
        })))
    }

    pub fn feedback_list(&self) -> Result<Vec<u8>> {
        let inbox = self.feedback.lock().unwrap();
        let triage = self.store.lock().unwrap().triage(feedback::GAME)?;
        Ok(report::encode_feedback(&inbox, &triage))
    }

    /// Stores the operator's decision; `false` when no such report is held.
    pub fn set_feedback(&self, set: &SetFeedback, now_ms: i64) -> Result<bool> {
        let mut inbox = self.feedback.lock().unwrap();
        let Some(report) = inbox.find(&set.source, set.id) else { return Ok(false) };
        let triage = Triage { report_ms: report.at_ms, state: set.state, note: set.note.clone(), changed_ms: now_ms };
        self.store.lock().unwrap().set_triage(&set.source, set.id, &triage)?;
        inbox.changed(now_ms);
        drop(inbox);
        self.bump();
        Ok(true)
    }

    /// Reads new feedback, or all that is held again when `full`. Errors are
    /// kept for the page, not returned.
    pub async fn read_feedback(&self, full: bool) {
        let Some(collector) = &self.collector else { return };
        let _one = self.reading_feedback.lock().await;
        let after = if full { 0 } else { self.feedback.lock().unwrap().newest_id() };
        let read = feedback::read(&collector.remote, collector.save.owner.as_deref(), &collector.feedback, after).await;
        if let Err(error) = &read {
            tracing::warn!("feedback read failed: {error:#}");
        }
        if self.feedback.lock().unwrap().apply(read, full, now_ms()) {
            self.bump();
        }
    }

    /// Reads the save once. Errors are kept in the status (and shown on the
    /// page), not returned. Without `force`, skips when the last poll began
    /// less than `MIN_REFRESH_GAP` ago; returns whether it read.
    pub async fn poll(&self, full: bool, force: bool) -> bool {
        let Some(collector) = &self.collector else { return false };
        let _one = self.polling.lock().await;
        let started = now_ms();
        {
            let mut status = self.status.lock().unwrap();
            let recent = status.last_attempt_ms.is_some_and(|t| started - t < MIN_REFRESH_GAP.as_millis() as i64);
            if recent && !force {
                return false;
            }
            status.last_attempt_ms = Some(started);
        }
        let result = collect::poll(&self.store, &collector.remote, &collector.save, full).await;
        if full {
            let cutoff = started - PRESENCE_DAYS * DAY_MS;
            if let Err(error) = self.store.lock().unwrap().prune_presence(cutoff) {
                tracing::warn!("pruning presence failed: {error:#}");
            }
        }
        let changed = {
            let mut status = self.status.lock().unwrap();
            let changed = match &result {
                Ok(applied) => {
                    status.poll_ok_ms = Some(started);
                    if applied.changed() {
                        tracing::info!(characters = applied.characters, removed = applied.removed, full, "polled");
                    }
                    let was_failing = !status.poll_error.is_empty();
                    status.poll_error.clear();
                    applied.changed() || was_failing
                }
                Err(error) => {
                    tracing::warn!("poll failed: {error:#}");
                    status.poll_error = format!("{error:#}");
                    true
                }
            };
            let store = self.store.lock().unwrap();
            for (key, value) in [
                ("last_attempt_ms", status.last_attempt_ms.map(|v| v.to_string())),
                ("poll_ok_ms", status.poll_ok_ms.map(|v| v.to_string())),
                ("poll_error", Some(status.poll_error.clone())),
            ] {
                if let Some(value) = value {
                    if let Err(error) = store.set_meta(key, &value) {
                        tracing::warn!("saving status failed: {error:#}");
                    }
                }
            }
            changed
        };
        if changed {
            self.bump();
        }
        true
    }

    /// Copies the new 日志 entries. Errors are kept in the status (and shown
    /// on the page), not returned.
    pub async fn read_log(&self, full: bool) {
        let Some(collector) = &self.collector else { return };
        let mut behind = self.reading_log.lock().await;
        let full = full || *behind;
        let read = event_log::read(&self.store, &collector.remote, &collector.save, full, now_ms()).await;
        *behind = full && !read.as_ref().is_ok_and(|r| !r.more);
        let (entries, error) = match read {
            Ok(read) => (read.entries, String::new()),
            Err(error) => (0, format!("{error:#}")),
        };
        if entries > 0 {
            tracing::info!(entries, more = *behind, full, "read the event log");
        }
        if !error.is_empty() {
            tracing::warn!("event log read failed: {error}");
        }
        let was = std::mem::replace(&mut self.status.lock().unwrap().log_error, error.clone());
        if entries > 0 || was != error {
            self.bump();
        }
    }

    /// Reads the save, then the 日志 of the characters in it, every
    /// `poll_secs`, fully every `FULL_POLL_EVERY`.
    pub async fn run_poll(self: Arc<Self>) {
        let (mut tick, full_every) = self.poll_rounds();
        for round in 0u64.. {
            tick.tick().await;
            let full = round % full_every == 0;
            self.poll(full, true).await;
            self.read_log(full).await;
        }
    }

    /// Reads the feedback just as often, in a loop of its own: when one of
    /// the two reads hangs, the other goes on.
    pub async fn run_feedback(self: Arc<Self>) {
        let (mut tick, full_every) = self.poll_rounds();
        for round in 0u64.. {
            tick.tick().await;
            self.read_feedback(round % full_every == 0).await;
        }
    }

    /// Ticks every `poll_secs`, and which rounds are full ones.
    fn poll_rounds(&self) -> (tokio::time::Interval, u64) {
        let poll_secs = u64::from(self.status.lock().unwrap().poll_secs.max(1));
        let mut tick = tokio::time::interval(Duration::from_secs(poll_secs));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        (tick, (FULL_POLL_EVERY.as_secs() / poll_secs).max(1))
    }

    /// Follows the server's journal for as long as the process runs,
    /// reconnecting after a growing pause when the stream ends.
    pub async fn run_follow(self: Arc<Self>) {
        let Some(collector) = &self.collector else { return };
        let mut pause = FOLLOW_RETRY_MIN;
        loop {
            let connected = now_ms();
            {
                let mut status = self.status.lock().unwrap();
                status.following = true;
                status.follow_since_ms = Some(connected);
            }
            self.bump();
            let on_entry = |added: bool| {
                if added {
                    self.status.lock().unwrap().last_line_ms = Some(now_ms());
                    self.bump();
                }
            };
            let error = match collect::follow(&self.store, &collector.remote, &collector.source, &collector.unit, on_entry).await {
                Ok(()) => "journal follow ended".to_string(),
                Err(error) => format!("{error:#}"),
            };
            tracing::warn!("{error}");
            {
                let mut status = self.status.lock().unwrap();
                status.following = false;
                status.follow_error = error;
            }
            self.bump();
            pause = if now_ms() - connected > 60_000 { FOLLOW_RETRY_MIN } else { (pause * 2).min(FOLLOW_RETRY_MAX) };
            tokio::time::sleep(pause).await;
            self.status.lock().unwrap().follow_error.clear();
        }
    }
}

/// Cuts `entries` (newest first, one more than `limit` when there are more) to
/// a page; returns the time the next page's entries are before, 0 for none.
/// Entries of one moment stay together, or the next page would miss some.
fn cut_page(entries: &mut Vec<LogEntry>, limit: usize) -> i64 {
    let Some(next) = entries.get(limit).map(|e| e.at_ms) else { return 0 };
    entries.truncate(limit);
    let together = entries.partition_point(|e| e.at_ms > next);
    if together == 0 {
        return next;
    }
    entries.truncate(together);
    next + 1
}

pub fn router(app: Arc<App>) -> Router {
    Router::new()
        .route("/api/report", get(get_report))
        .route("/api/refresh", post(post_refresh))
        .route("/api/live", get(get_live))
        .route("/api/feedback", get(get_feedback).post(post_feedback).layer(DefaultBodyLimit::max(MAX_BODY)))
        .route("/api/player/{account}/{name}", get(get_player))
        .route("/", get(index))
        .route("/{*path}", get(asset))
        .with_state(app)
}

async fn get_report(State(app): State<Arc<App>>) -> Response<Body> {
    report_response(&app)
}

async fn post_refresh(State(app): State<Arc<App>>) -> Response<Body> {
    if app.poll(false, false).await {
        app.read_log(false).await;
        app.read_feedback(false).await;
    }
    report_response(&app)
}

fn report_response(app: &App) -> Response<Body> {
    match app.report(now_ms()) {
        Ok(bytes) => respond(StatusCode::OK, REPORT_TYPE, "no-store", bytes),
        Err(error) => {
            tracing::error!("report failed: {error:#}");
            plain(StatusCode::INTERNAL_SERVER_ERROR, "report failed")
        }
    }
}

async fn get_feedback(State(app): State<Arc<App>>) -> Response<Body> {
    feedback_response(&app)
}

async fn post_feedback(State(app): State<Arc<App>>, headers: HeaderMap, body: Bytes) -> Response<Body> {
    if !headers.contains_key(header::ORIGIN) || !same_origin(&headers) {
        return plain(StatusCode::FORBIDDEN, "cross-origin change refused");
    }
    let Some(set) = report::decode_set_feedback(&body) else {
        return plain(StatusCode::BAD_REQUEST, "not a feedback change");
    };
    if set.note.chars().count() > feedback::MAX_NOTE_CHARS {
        return plain(StatusCode::BAD_REQUEST, "the note is too long");
    }
    match app.set_feedback(&set, now_ms()) {
        Ok(true) => feedback_response(&app),
        Ok(false) => plain(StatusCode::NOT_FOUND, "no such feedback"),
        Err(error) => {
            tracing::error!("storing a feedback state failed: {error:#}");
            plain(StatusCode::INTERNAL_SERVER_ERROR, "not stored")
        }
    }
}

fn feedback_response(app: &App) -> Response<Body> {
    match app.feedback_list() {
        Ok(bytes) => respond(StatusCode::OK, REPORT_TYPE, "no-store", bytes),
        Err(error) => {
            tracing::error!("feedback failed: {error:#}");
            plain(StatusCode::INTERNAL_SERVER_ERROR, "feedback failed")
        }
    }
}

#[derive(Debug, Deserialize)]
struct DetailQuery {
    before: Option<i64>,
    category: Option<String>,
    limit: Option<usize>,
}

async fn get_player(
    State(app): State<Arc<App>>,
    UrlPath((account, name)): UrlPath<(String, String)>,
    Query(query): Query<DetailQuery>,
) -> Response<Body> {
    let limit = query.limit.unwrap_or(DETAIL_PAGE).clamp(1, DETAIL_PAGE_MAX);
    let category = query.category.as_deref().filter(|c| !c.is_empty());
    match app.detail(&account, &name, query.before.unwrap_or(0).max(0), category, limit, now_ms()) {
        Ok(Some(bytes)) => respond(StatusCode::OK, REPORT_TYPE, "no-store", bytes),
        Ok(None) => plain(StatusCode::NOT_FOUND, "no such character"),
        Err(error) => {
            tracing::error!("detail failed: {error:#}");
            plain(StatusCode::INTERNAL_SERVER_ERROR, "detail failed")
        }
    }
}

/// Whether a request comes from this server's own page: browsers
/// send `Origin`, and its host must be the `Host` the request was sent to.
pub fn same_origin(headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(header::ORIGIN) else { return true };
    let host = headers.get(header::HOST).and_then(|h| h.to_str().ok());
    let origin_host = origin.to_str().ok().and_then(|o| o.split_once("://")).map(|(_, rest)| rest);
    matches!((origin_host, host), (Some(a), Some(b)) if a.eq_ignore_ascii_case(b))
}

async fn get_live(State(app): State<Arc<App>>, headers: HeaderMap, ws: WebSocketUpgrade) -> Response<Body> {
    if !same_origin(&headers) {
        return plain(StatusCode::FORBIDDEN, "cross-origin WebSocket refused");
    }
    ws.on_upgrade(move |socket| live(app, socket)).into_response()
}

async fn live(app: Arc<App>, mut socket: WebSocket) {
    let mut version = app.version.subscribe();
    let mut heartbeat = tokio::time::interval_at(tokio::time::Instant::now() + PUSH_EVERY, PUSH_EVERY);
    loop {
        version.borrow_and_update();
        let bytes = match app.report(now_ms()) {
            Ok(bytes) => bytes,
            Err(error) => {
                tracing::error!("report failed: {error:#}");
                return;
            }
        };
        if socket.send(Message::Binary(bytes.into())).await.is_err() {
            return;
        }
        loop {
            tokio::select! {
                changed = version.changed() => {
                    if changed.is_err() {
                        return;
                    }
                    tokio::time::sleep(PUSH_DEBOUNCE).await;
                    break;
                }
                _ = heartbeat.tick() => break,
                message = socket.recv() => match message {
                    None | Some(Err(_)) | Some(Ok(Message::Close(_))) => return,
                    // Pings are answered by the socket; the page sends nothing else.
                    Some(Ok(_)) => {}
                },
            }
        }
    }
}

async fn index(State(app): State<Arc<App>>) -> Response<Body> {
    serve_file(&app.web_dir, "index.html")
}

async fn asset(State(app): State<Arc<App>>, UrlPath(path): UrlPath<String>) -> Response<Body> {
    serve_file(&app.web_dir, &path)
}

/// The content type of a file the page may load, or None for anything else.
pub fn content_type(path: &str) -> Option<&'static str> {
    Some(match Path::new(path).extension()?.to_str()? {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        _ => return None,
    })
}

fn serve_file(root: &Path, path: &str) -> Response<Body> {
    let relative = Path::new(path);
    let safe = relative.components().all(|c| matches!(c, Component::Normal(name) if !name.to_string_lossy().starts_with('.')));
    let Some(kind) = content_type(path).filter(|_| safe) else { return plain(StatusCode::NOT_FOUND, "not found") };
    let Ok(bytes) = std::fs::read(root.join(relative)) else { return plain(StatusCode::NOT_FOUND, "not found") };
    // Vite names built assets by content hash; the page itself must revalidate.
    let cache = if path.starts_with("assets/") { "public, max-age=31536000, immutable" } else { "no-cache" };
    respond(StatusCode::OK, kind, cache, bytes)
}

fn plain(status: StatusCode, text: &'static str) -> Response<Body> {
    respond(status, "text/plain; charset=utf-8", "no-store", text.as_bytes().to_vec())
}

fn respond(status: StatusCode, kind: &'static str, cache: &'static str, body: Vec<u8>) -> Response<Body> {
    let mut response = Response::new(Body::from(body));
    *response.status_mut() = status;
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(kind));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(CSP));
    headers.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    response
}

#[cfg(test)]
mod tests;
