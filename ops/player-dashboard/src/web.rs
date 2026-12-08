//! HTTP: the page (built by `web/`, Vite + React + Mantine) and its data.
//!
//! * `GET /api/report` → one FlatBuffers `Report` (`application/x-flatbuffers`).
//! * `POST /api/refresh` → collect now (at most once per `MIN_REFRESH_GAP`),
//!   then the report.
//! * `GET /` and `GET /<file>` → the built page. Only its own file types are
//!   served (html, js, css, svg, png, ico, woff2): never JSON, never a path
//!   outside the web directory.
//!
//! Bind it to a private network address only: the report lists account and
//! character names.

use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::Result;
use axum::body::Body;
use axum::extract::{Path as UrlPath, State};
use axum::http::{header, HeaderValue, Response, StatusCode};
use axum::routing::{get, post};
use axum::Router;

use crate::collect::{self, Ssh};
use crate::report::{self, Status};
use crate::store::Store;

pub const REPORT_TYPE: &str = "application/x-flatbuffers";
const MIN_REFRESH_GAP: Duration = Duration::from_secs(20);
const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; \
connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'";

/// Where and how to collect; `None` in tests and for a read-only viewer.
pub struct Collector {
    pub remote: Ssh,
    pub source: String,
    pub unit: String,
    pub save_path: String,
}

pub struct App {
    pub store: Mutex<Store>,
    pub status: Mutex<Status>,
    pub web_dir: PathBuf,
    pub tz_offset_minutes: i32,
    pub chart_days: i64,
    pub collector: Option<Collector>,
    /// One collection at a time.
    pub collecting: tokio::sync::Mutex<()>,
}

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

impl App {
    /// The status saved by the previous run, so a restart keeps showing it.
    pub fn load_status(store: &Store, interval_secs: u32) -> Result<Status> {
        Ok(Status {
            ingest_ok_ms: store.meta_ms("ingest_ok_ms")?,
            snapshot_ms: store.meta_ms("snapshot_ms")?,
            last_attempt_ms: store.meta_ms("last_attempt_ms")?,
            last_error: store.meta("last_error")?.unwrap_or_default(),
            collecting: false,
            interval_secs,
        })
    }

    pub fn report(&self, now_ms: i64) -> Result<Vec<u8>> {
        let (events, characters, accounts_total) = {
            let store = self.store.lock().unwrap();
            (store.events()?, store.characters()?, store.meta("accounts_total")?.and_then(|v| v.parse().ok()))
        };
        let status = self.status.lock().unwrap().clone();
        Ok(report::encode(&report::Inputs {
            events: &events,
            characters: &characters,
            accounts_total,
            status: &status,
            now_ms,
            tz_offset_minutes: self.tz_offset_minutes,
            chart_days: self.chart_days,
        }))
    }

    /// Fetches new log lines and the save snapshot. Errors are kept in the
    /// status (and shown on the page), not returned.
    pub async fn collect(&self, force: bool) {
        let Some(collector) = &self.collector else { return };
        let _one = self.collecting.lock().await;
        let started = now_ms();
        {
            let mut status = self.status.lock().unwrap();
            let recent = status.last_attempt_ms.is_some_and(|t| started - t < MIN_REFRESH_GAP.as_millis() as i64);
            if recent && !force {
                return;
            }
            status.collecting = true;
            status.last_attempt_ms = Some(started);
        }
        let result = async {
            let added =
                collect::ingest(&self.store, &collector.remote, &collector.source, &collector.unit, started, None, None)
                    .await?;
            self.status.lock().unwrap().ingest_ok_ms = Some(started);
            let characters = collect::snapshot(&self.store, &collector.remote, &collector.save_path, started).await?;
            anyhow::Ok((added, characters))
        }
        .await;
        let mut status = self.status.lock().unwrap();
        status.collecting = false;
        match result {
            Ok((added, characters)) => {
                status.snapshot_ms = Some(started);
                status.last_error.clear();
                tracing::info!(added, characters, "collected");
            }
            Err(error) => {
                status.last_error = format!("{error:#}");
                tracing::warn!("collection failed: {error:#}");
            }
        }
        let store = self.store.lock().unwrap();
        for (key, value) in [
            ("last_attempt_ms", status.last_attempt_ms.map(|v| v.to_string())),
            ("ingest_ok_ms", status.ingest_ok_ms.map(|v| v.to_string())),
            ("last_error", Some(status.last_error.clone())),
        ] {
            if let Some(value) = value {
                if let Err(error) = store.set_meta(key, &value) {
                    tracing::warn!("saving status failed: {error:#}");
                }
            }
        }
    }
}

pub fn router(app: Arc<App>) -> Router {
    Router::new()
        .route("/api/report", get(get_report))
        .route("/api/refresh", post(post_refresh))
        .route("/", get(index))
        .route("/{*path}", get(asset))
        .with_state(app)
}

async fn get_report(State(app): State<Arc<App>>) -> Response<Body> {
    report_response(&app)
}

async fn post_refresh(State(app): State<Arc<App>>) -> Response<Body> {
    app.collect(false).await;
    report_response(&app)
}

fn report_response(app: &App) -> Response<Body> {
    match app.report(now_ms()) {
        Ok(bytes) => respond(StatusCode::OK, REPORT_TYPE, "no-store", bytes),
        Err(error) => {
            tracing::error!("report failed: {error:#}");
            respond(StatusCode::INTERNAL_SERVER_ERROR, "text/plain; charset=utf-8", "no-store", b"report failed".to_vec())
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
    let not_found = || respond(StatusCode::NOT_FOUND, "text/plain; charset=utf-8", "no-store", b"not found".to_vec());
    let relative = Path::new(path);
    let safe = relative.components().all(|c| matches!(c, Component::Normal(name) if !name.to_string_lossy().starts_with('.')));
    let Some(kind) = content_type(path).filter(|_| safe) else { return not_found() };
    let Ok(bytes) = std::fs::read(root.join(relative)) else { return not_found() };
    // Vite names built assets by content hash; the page itself must revalidate.
    let cache = if path.starts_with("assets/") { "public, max-age=31536000, immutable" } else { "no-cache" };
    respond(StatusCode::OK, kind, cache, bytes)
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
