//! Error reports of the phone client (docs/architecture/client-observability.md):
//! the rules of the desktop shell (`desktop/electron/crash_report.js`), the
//! same receiver.
//!
//! - an error the engine or a script raised (`ClientLog.gd`);
//! - a panic of this library: the process ends at once, so the hook leaves a
//!   file and the next start sends it;
//! - a run cut short while the player was looking at it (out of memory, a
//!   native crash): it left its mark behind, and Android says why.
//!
//! The game's thread only hands words over; besides the panic hook it touches
//! one small file, at the start and when the app leaves the screen. Without
//! `XLQY_SENTRY_DSN` at build time there is no thread, no file and no request.

mod budget;
mod disk;
mod event;
mod exit;
mod scrub;
mod worker;

/// The panic text, as in the browser client.
#[path = "../../../../src/runtime/crash_report/format.rs"]
#[allow(dead_code)]
mod format;

use std::collections::VecDeque;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use disk::Disk;
use event::{Config, Crumb, Report};

pub(crate) use event::Phone;
use worker::Job;

/// Notes that go with a report.
const CRUMBS: usize = 100;
/// Notes and reports waiting for the thread; more are dropped, never waited for.
const QUEUE: usize = 256;

static CRUMB_LOG: Mutex<VecDeque<Crumb>> = Mutex::new(VecDeque::new());
static ENABLED: AtomicBool = AtomicBool::new(false);
/// A panic is on its way out: what the engine prints about it is no second error.
static PANICKED: AtomicBool = AtomicBool::new(false);
static REPORTER: OnceLock<Reporter> = OnceLock::new();

struct Reporter {
    jobs: SyncSender<Job>,
    disk: Disk,
    config: Config,
    phone: Phone,
    /// The mark the last run left, until [`run_was_cut`] is answered.
    cut_run: Mutex<Option<disk::Mark>>,
}

/// Called once, when the options are loaded. `dir`: the app's private folder.
pub(crate) fn start(dir: Option<&Path>, phone: Phone, enabled: bool) {
    let (Some(config), Some(dir)) = (Config::of_build(), dir) else { return };
    if REPORTER.get().is_some() {
        return;
    }
    let disk = Disk::new(dir.join("error-reports"));
    // A panic has its own report, with more in it.
    let cut_run = Mutex::new(disk.take_mark().filter(|_| enabled && !disk.has_panic()));
    let (jobs, inbox) = sync_channel(QUEUE);
    ENABLED.store(enabled, Ordering::Release);
    let worker = worker::Worker::new(config.clone(), phone.clone(), disk.clone(), worker::post);
    if std::thread::Builder::new()
        .name("error-reports".into())
        .spawn(move || worker.run(&inbox))
        .is_err()
    {
        return;
    }
    let reporter = Reporter { jobs, disk, config, phone, cut_run };
    if REPORTER.set(reporter).is_ok() {
        install_panic_hook();
        foreground(true);
    }
}

/// 发送错误报告 in 系统设置.
pub(crate) fn set_enabled(on: bool) {
    let Some(reporter) = REPORTER.get() else { return };
    if ENABLED.swap(on, Ordering::AcqRel) != on {
        let _ = reporter.jobs.try_send(Job::Switched);
    }
}

fn enabled() -> bool {
    ENABLED.load(Ordering::Acquire)
}

/// The game is on the screen (`true`), or it went to the back or quits: Android
/// may end it at any time from now on, and nothing is wrong.
pub(crate) fn foreground(on: bool) {
    if let Some(reporter) = REPORTER.get() {
        // At once: a process in the back may never run its threads again.
        reporter.disk.set_front(on);
        if on {
            let _ = reporter.jobs.try_send(Job::Mark);
        }
    }
}

/// What a note may be about. The log itself never leaves the phone: a report
/// carries these notes and nothing else of the run before it.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Topic {
    Connection,
    Loading,
    /// The page that is open, the app in front or in the back.
    Scene,
    Memory,
    Error,
}

impl Topic {
    fn name(self) -> &'static str {
        match self {
            Self::Connection => "connection",
            Self::Loading => "loading",
            Self::Scene => "scene",
            Self::Memory => "memory",
            Self::Error => "error",
        }
    }
}

/// Remember something for the next report. `words`: a technical text of the
/// program; names, chat and texts of the server do not belong here.
pub(crate) fn note(topic: Topic, words: &str) {
    let Some(reporter) = REPORTER.get() else { return };
    if enabled() {
        let note = Crumb { at: now(), topic: topic.name(), text: words.to_owned() };
        let _ = reporter.jobs.try_send(Job::Note(note));
    }
}

/// An error of the engine or, where the engine tells them, of a script.
pub(crate) fn engine_error(words: &str, place: &str, script: bool) {
    let Some(reporter) = REPORTER.get() else { return };
    if enabled() && !PANICKED.load(Ordering::Acquire) {
        let kind = if script { "script" } else { "engine" };
        let report = Report::new(kind, format!("{place}: {words}"));
        let _ = reporter.jobs.try_send(Job::Report(report));
    }
}

/// Server-pushed on-demand diagnostic log collection (`S2cDiagnosticLogRequest`).
/// Silently skips when `发送错误报告` is off; runs network I/O only on the background worker thread.
pub(crate) fn handle_diagnostic_log_request(
    request_id: String,
    upload_url: String,
    token: String,
    expires_unix_ms: u64,
    max_bytes: u32,
    include: String,
) {
    let Some(reporter) = REPORTER.get() else { return };
    if !enabled() {
        return;
    }
    let _ = reporter.jobs.try_send(Job::DiagUpload(worker::DiagUploadRequest {
        request_id,
        upload_url,
        token,
        expires_unix_ms,
        max_bytes,
        include,
    }));
}

/// Whether the last run ended while the player was looking at it, without a
/// goodbye. The caller then asks Android why and calls [`cut_run`].
pub(crate) fn run_was_cut() -> bool {
    REPORTER.get().is_some_and(|reporter| reporter.cut_run.lock().unwrap().is_some())
}

/// What Android remembers of the last end of this app; `reason` 0: nothing.
pub(crate) fn cut_run(reason: i32, ended_at: i64, memory_kb: i64) {
    let Some(reporter) = REPORTER.get() else { return };
    let Some(mark) = reporter.cut_run.lock().unwrap().take() else { return };
    let told = exit::Told { reason, ended_at, memory_kb };
    if let Some(report) = exit::report(&mark, &told) {
        let _ = reporter.jobs.try_send(Job::Report(report));
    }
}

/// The process ends right after the hook: write the report down now. It takes
/// no lock it would have to wait for, as the panicking thread may hold it.
fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if enabled() && !PANICKED.swap(true, Ordering::AcqRel) {
            let place = info.location().map(|at| (at.file(), at.line(), at.column()));
            write_panic(format::payload_message(info.payload()), place);
        }
        previous(info);
    }));
}

fn write_panic(message: &str, place: Option<(&str, u32, u32)>) {
    let Some(reporter) = REPORTER.get() else { return };
    let known = scrub::Known::try_now();
    // Without the names at hand the words stay here.
    let message = if known.is_some() { message } else { "(not told)" };
    let mut report = Report::new("panic", format::panic_text(message, place, None));
    report.level = "fatal";
    let crumbs = CRUMB_LOG.try_lock().map(|log| log.iter().cloned().collect()).unwrap_or_default();
    let known = known.unwrap_or_default();
    let body = event::build(&report, &reporter.phone, &reporter.config, crumbs, &known, &reporter.disk);
    reporter.disk.write_panic(&body);
}

fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |age| age.as_secs_f64())
}

#[cfg(test)]
mod tests;
