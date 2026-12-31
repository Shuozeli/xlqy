//! One report as the receiver reads it (a Sentry event envelope).

use std::hash::{BuildHasher, Hasher};
use std::time::Instant;

use serde_json::{json, Map, Value};

use super::disk::Disk;
use super::scrub::{self, Known};
use super::now;
use crate::view_json::with;

/// A whole report; the oldest notes go first.
const MAX_BYTES: usize = 64 * 1024;
const MESSAGE_CHARS: usize = 2_000;

/// Where to send, from the build (never in the repository).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Config {
    dsn: String,
    pub url: String,
    environment: String,
}

impl Config {
    pub fn of_build() -> Option<Self> {
        let environment = option_env!("XLQY_SENTRY_ENVIRONMENT").filter(|name| !name.is_empty());
        Self::parse(option_env!("XLQY_SENTRY_DSN")?, environment.unwrap_or("production"))
    }

    pub fn parse(dsn: &str, environment: &str) -> Option<Self> {
        let (scheme, rest) = dsn.trim().split_once("://")?;
        let (key, rest) = rest.split_once('@')?;
        let key = key.split(':').next()?;
        let (base, project) = rest.trim_end_matches('/').rsplit_once('/')?;
        let sound = matches!(scheme, "http" | "https")
            && !key.is_empty()
            && key.bytes().all(|byte| byte.is_ascii_alphanumeric())
            && !base.is_empty()
            && !project.is_empty()
            && project.bytes().all(|byte| byte.is_ascii_digit());
        sound.then(|| Self {
            dsn: format!("{scheme}://{key}@{base}/{project}"),
            url: format!("{scheme}://{base}/api/{project}/envelope/?sentry_version=7&sentry_key={key}"),
            environment: environment.to_owned(),
        })
    }
}

/// This phone and this build.
#[derive(Clone, Debug)]
pub(crate) struct Phone {
    pub release: String,
    /// The number of the running logic update; 0: the one in the package.
    pub logic: u64,
    pub system: String,
    pub system_version: String,
    pub model: String,
    pub started: Instant,
}

#[derive(Clone, Debug)]
pub(crate) struct Crumb {
    pub at: f64,
    /// A name of `Topic`.
    pub topic: &'static str,
    pub text: String,
}

#[derive(Clone, Debug)]
pub(crate) struct Report {
    pub kind: &'static str,
    pub level: &'static str,
    pub message: String,
    pub at: f64,
    /// Version and logic number of the run it happened in, if not this one.
    pub release: Option<(String, u64)>,
    pub extra: Vec<(&'static str, i64)>,
}

impl Report {
    pub fn new(kind: &'static str, message: String) -> Self {
        Self { kind, level: "error", message, at: now(), release: None, extra: Vec::new() }
    }
}

/// The envelope to post.
pub(super) fn build(
    report: &Report,
    phone: &Phone,
    config: &Config,
    crumbs: Vec<Crumb>,
    known: &Known,
    disk: &Disk,
) -> String {
    let (release, logic) =
        report.release.clone().unwrap_or_else(|| (phone.release.clone(), phone.logic));
    let tags = json!({ "kind": report.kind, "process": "phone", "logic": logic.to_string() });
    let mut extra = Map::new();
    extra.insert("minutes_running".into(), (phone.started.elapsed().as_secs() / 60).into());
    if let Some((free, total)) = memory_mb() {
        extra.insert("free_memory_mb".into(), free.into());
        extra.insert("memory_mb".into(), total.into());
    }
    for (key, value) in &report.extra {
        extra.insert((*key).into(), (*value).into());
    }
    let message: String = scrub::error_text(&report.message, known).chars().take(MESSAGE_CHARS).collect();
    let id = random_id();
    // The notes before the error; a run that is over left none.
    let mut lines: Vec<Value> = crumbs
        .into_iter()
        .filter(|_| report.release.is_none())
        .map(|note| json!({ "timestamp": note.at, "category": note.topic, "message": note.text }))
        .collect();
    let event = json!({
        "event_id": id,
        "timestamp": report.at,
        "platform": "native",
        "level": report.level,
        "logger": "godot.client",
        "release": release,
        "environment": config.environment,
        "message": { "formatted": message },
        "tags": tags,
        "extra": extra,
        "user": { "id": disk.device() },
        "contexts": {
            "os": { "name": phone.system, "version": phone.system_version },
            "device": { "model": phone.model },
        },
    });
    let bare = event.to_string().len() + 512;
    let mut size = bare + lines.iter().map(|line| line.to_string().len() + 1).sum::<usize>();
    let mut from = 0;
    while size > MAX_BYTES && from < lines.len() {
        size -= lines[from].to_string().len() + 1;
        from += 1;
    }
    let event = with(event, json!({ "breadcrumbs": { "values": lines.split_off(from) } }));
    let header = json!({ "event_id": id, "dsn": config.dsn, "sdk": { "name": "xlqy.phone", "version": "1" } });
    format!("{header}\n{}\n{event}\n", json!({ "type": "event" }))
}

/// 32 random hexadecimal digits.
pub(super) fn random_id() -> String {
    // `RandomState` is seeded by the system for every process and counts on.
    let part = || {
        let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
        hasher.write_u64(now().to_bits());
        hasher.finish()
    };
    format!("{:016x}{:016x}", part(), part())
}

/// Free and whole memory of the phone.
pub(super) fn memory_mb() -> Option<(u64, u64)> {
    let text = std::fs::read_to_string("/proc/meminfo").ok()?;
    let field = |name: &str| {
        let line = text.lines().find(|line| line.starts_with(name))?;
        line.split_whitespace().nth(1)?.parse::<u64>().ok().map(|kilobytes| kilobytes / 1024)
    };
    Some((field("MemAvailable:")?, field("MemTotal:")?))
}
