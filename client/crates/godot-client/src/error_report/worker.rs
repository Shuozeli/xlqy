//! The thread that builds, counts and sends the reports.

use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

use serde::Deserialize;

use super::budget::Budget;
use super::disk::{Disk, Mark};
use super::event::{self, Config, Crumb, Phone, Report};
use super::scrub::{self, Known};
use super::{enabled, now, Topic, CRUMBS, CRUMB_LOG};

const MEMORY_EVERY: Duration = Duration::from_secs(60);
const MEMORY_STEP_MB: u64 = 200;

pub(super) struct DiagUploadRequest {
    pub request_id: String,
    pub upload_url: String,
    pub token: String,
    pub expires_unix_ms: u64,
    pub max_bytes: u32,
    pub include: String,
}

pub(super) enum Job {
    Note(Crumb),
    Report(Report),
    /// Server-pushed on-demand diagnostic log collection (3.0.8).
    DiagUpload(DiagUploadRequest),
    /// 发送错误报告 was changed.
    Switched,
    /// The game came to the front.
    Mark,
}

/// What is read back of an event that an earlier run kept.
#[derive(Default, Deserialize)]
struct KeptEvent {
    message: KeptMessage,
}

#[derive(Default, Deserialize)]
struct KeptMessage {
    formatted: String,
}

pub(super) struct Worker<P> {
    config: Config,
    phone: Phone,
    disk: Disk,
    budget: Budget,
    /// Posts a body; whether the receiver answered at all.
    post: P,
    /// No connection once: this run keeps its reports for the next start.
    offline: bool,
    /// The free memory last noted.
    free_mb: u64,
}

impl<P: FnMut(&str, &str) -> bool> Worker<P> {
    pub fn new(config: Config, phone: Phone, disk: Disk, post: P) -> Self {
        let budget = Budget::new(&disk.counts());
        Self { config, phone, disk, budget, post, offline: false, free_mb: 0 }
    }

    #[cfg(test)]
    pub fn disk_for_test(&self) -> Disk {
        self.disk.clone()
    }

    pub fn run(mut self, inbox: &Receiver<Job>) {
        self.begin();
        loop {
            match inbox.recv_timeout(MEMORY_EVERY) {
                Ok(job) => self.take(job),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            self.note_memory();
        }
    }

    /// What earlier runs left: a kept report has this one more chance.
    pub fn begin(&mut self) {
        if !enabled() {
            self.disk.forget();
            return;
        }
        for body in self.disk.take_waiting() {
            if !(self.post)(&self.config.url, &body) {
                self.offline = true;
            }
        }
        if let Some(body) = self.disk.take_panic() {
            let what = body.lines().nth(2).unwrap_or_default();
            let what: KeptEvent = serde_json::from_str(what).unwrap_or_default();
            if self.may_send("panic", &what.message.formatted) {
                self.send(&body);
            }
        }
    }

    pub fn take(&mut self, job: Job) {
        match job {
            Job::Note(note) => keep_note(note),
            Job::Mark => self.leave_mark(),
            Job::Switched => {
                if enabled() {
                    self.leave_mark();
                } else {
                    self.disk.forget();
                    CRUMB_LOG.lock().unwrap_or_else(|lock| lock.into_inner()).clear();
                }
            }
            Job::Report(report) => {
                if enabled() && self.may_send(report.kind, &report.message) {
                    let crumbs = kept_notes();
                    let known = Known::now();
                    let body =
                        event::build(&report, &self.phone, &self.config, crumbs, &known, &self.disk);
                    self.send(&body);
                    let text = format!("{}: {}", report.kind, report.message);
                    keep_note(Crumb { at: report.at, topic: Topic::Error.name(), text });
                }
            }
            Job::DiagUpload(req) => {
                self.upload_diag_log(&req);
            }
        }
    }

    fn upload_diag_log(&self, req: &DiagUploadRequest) {
        if !enabled() {
            return;
        }
        let now_ms = (now() * 1000.0) as u64;
        if req.request_id.is_empty()
            || req.token.is_empty()
            || req.expires_unix_ms <= now_ms
            || !(req.upload_url.starts_with("https://")
                || req.upload_url.starts_with("http://127.0.0.1")
                || req.upload_url.starts_with("http://localhost"))
        {
            return;
        }
        let max_bytes = (req.max_bytes as usize).clamp(1024, 1024 * 1024);
        let known = Known::now();
        let mut text = format!(
            "# xlqy diag-log client=android release={} logic={} include={}\n",
            self.phone.release, self.phone.logic, req.include
        );
        for crumb in kept_notes() {
            let line = format!(
                "{:.3} [{}] {}\n",
                crumb.at,
                crumb.topic,
                scrub::note_text(&crumb.text, &known)
            );
            if text.len() + line.len() > max_bytes {
                break;
            }
            text.push_str(&line);
        }
        let _ = post_diag_log(&req.upload_url, &req.request_id, &req.token, text.as_bytes());
    }

    /// The free memory, when it has changed much.
    fn note_memory(&mut self) {
        let Some((free, _)) = event::memory_mb() else { return };
        if enabled() && free.abs_diff(self.free_mb) >= MEMORY_STEP_MB {
            self.free_mb = free;
            let text = format!("{free} MB free");
            keep_note(Crumb { at: now(), topic: Topic::Memory.name(), text });
        }
    }

    fn leave_mark(&self) {
        if !enabled() {
            return;
        }
        let mark = Mark {
            started: (now() as u64).saturating_sub(self.phone.started.elapsed().as_secs()),
            release: self.phone.release.clone(),
            logic: self.phone.logic,
        };
        self.disk.leave_mark(&mark);
    }

    fn may_send(&mut self, kind: &str, message: &str) -> bool {
        let ok = self.budget.take(kind, message, now() as u64 / 86_400);
        if ok {
            self.disk.save_counts(&self.budget.save());
        }
        ok
    }

    fn send(&mut self, body: &str) {
        if !enabled() {
            return;
        }
        if self.offline || !(self.post)(&self.config.url, body) {
            self.offline = true;
            self.disk.keep(body);
        }
    }
}

fn kept_notes() -> Vec<Crumb> {
    let log = CRUMB_LOG.lock().unwrap_or_else(|lock| lock.into_inner());
    log.iter().cloned().collect()
}

/// Names go out of the words while the world that knows them is there.
fn keep_note(mut note: Crumb) {
    note.text = scrub::note_text(&note.text, &Known::now());
    let mut log = CRUMB_LOG.lock().unwrap_or_else(|lock| lock.into_inner());
    while log.len() >= CRUMBS {
        log.pop_front();
    }
    log.push_back(note);
}

/// Any answer counts as delivered: what the receiver refuses once it would
/// refuse again.
pub(super) fn post(url: &str, body: &str) -> bool {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .http_status_as_error(false)
        .build()
        .into();
    agent.post(url).content_type("text/plain;charset=UTF-8").send(body).is_ok()
}

pub(super) fn post_diag_log(url: &str, request_id: &str, token: &str, body: &[u8]) -> bool {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .http_status_as_error(false)
        .build()
        .into();
    agent
        .post(url)
        .header("X-Diag-Request-Id", request_id)
        .header("X-Diag-Token", token)
        .header("X-Diag-Client", "android")
        .content_type("text/plain; charset=utf-8")
        .send(body)
        .is_ok()
}
