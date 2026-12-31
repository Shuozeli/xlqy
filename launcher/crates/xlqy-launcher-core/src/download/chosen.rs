//! Downloading from the host that is fast for this player ([`crate::choice`]):
//! the choice at the start and the workers' side of it.

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::*;
use crate::choice::{describe, race, raceable, winner, ChoicePolicy, Piece};
use crate::mirrors::{host_level, missing, moved};

/// Failures in a row that put a host out for a while.
const STRIKES: usize = 2;
/// A host that lacks more than this share of the last files (each weighs
/// `LAST`) is left for a while: it is still being filled.
const LACKS: f64 = 0.5;
const LAST: f64 = 0.15;
/// Files that a host is asked for until it has one, when it is measured, and
/// how many of the operation's files take turns in that.
const ASKED: usize = 4;
const TURNS: usize = 64;

pub(super) struct Chosen {
    pub(super) policy: ChoicePolicy,
    pub(super) hosts: Vec<String>,
    /// Known speeds, by host; the order in which others are tried.
    pub(super) rates: Mutex<Vec<Option<f64>>>,
    current: AtomicUsize,
    /// Has the present host shown that it is better? Until then transfers
    /// from the last one go on there.
    pub(super) sure: AtomicBool,
    strikes: Vec<AtomicUsize>,
    /// By host: the share of files it lacked lately, and whether it was ever
    /// left for that.
    lacked: Mutex<Vec<(f64, bool)>>,
    /// Files to measure with.
    pieces: Vec<Piece>,
    /// Too little to download for a measure: whoever answered first will do.
    little: bool,
    turn: AtomicUsize,
    /// By host: bytes received, and transfers at work.
    pub(super) bytes: Vec<AtomicU64>,
    pub(super) busy: Vec<AtomicUsize>,
    pub(super) changing: Mutex<()>,
}

struct Busy<'a>(&'a AtomicUsize);

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

impl Chosen {
    /// `None`: no choice to make (one host, local files, or switched off).
    pub(super) fn new(health: &Health, tiers: &Tiers, items: &VecDeque<Item>) -> Option<Self> {
        let hosts: Vec<String> = tiers.primary.iter().chain(&tiers.backup).cloned().collect();
        let policy = health.choice()?;
        // Large enough to measure with, from all over the list.
        let enough = items.iter().map(|item| item.blob.stored_length).max()?.min(policy.piece);
        let large: Vec<&Item> = items.iter().filter(|item| item.blob.stored_length >= enough).collect();
        let pieces = large.iter().step_by(large.len().div_ceil(TURNS)).map(|item| (item.rel.clone(), Some(item.blob.stored_length))).collect();
        raceable(&hosts).then(|| Self {
            policy,
            rates: Mutex::new(vec![None; hosts.len()]),
            current: AtomicUsize::new(0),
            sure: AtomicBool::new(true),
            strikes: hosts.iter().map(|_| AtomicUsize::new(0)).collect(),
            lacked: Mutex::new(vec![(0.0, false); hosts.len()]),
            pieces,
            little: items.iter().map(|item| item.blob.stored_length).sum::<u64>() < 2 * policy.piece,
            turn: AtomicUsize::new(0),
            bytes: hosts.iter().map(|_| AtomicU64::new(0)).collect(),
            busy: hosts.iter().map(|_| AtomicUsize::new(0)).collect(),
            changing: Mutex::new(()),
            hosts,
        })
    }

    pub(super) fn now(&self) -> usize {
        self.current.load(Ordering::Acquire)
    }

    pub(super) fn delivered(&self, host: usize, bytes: u64) {
        self.bytes[host].fetch_add(bytes, Ordering::Relaxed);
    }

    /// Could another host take over from `host`?
    pub(super) fn others(&self, health: &Health, host: usize) -> bool {
        self.hosts.iter().enumerate().any(|(i, url)| i != host && !health.cooling(url))
    }

    /// Should this transfer from `host` go on at the new one? One that ends
    /// soon stays, and none goes to a host that may lack the file: what came
    /// so far could be lost (no Range).
    pub(super) fn left_behind(&self, host: usize, remaining: u64, got: u64, since: Instant) -> bool {
        if host == self.now() || !self.sure.load(Ordering::Acquire) || self.lacked.lock().unwrap_or_else(|p| p.into_inner())[self.now()].1 {
            return false;
        }
        let rate = got as f64 / since.elapsed().as_secs_f64().max(0.001);
        remaining.saturating_sub(got) as f64 / rate.max(1.0) > self.policy.look_after.as_secs_f64() * 2.0
    }

    /// The present host, or for a file that failed there the next best.
    fn host_for(&self, health: &Health, failed: &[usize]) -> Option<usize> {
        let usable = |i: usize| !failed.contains(&i) && !health.cooling(&self.hosts[i]);
        if usable(self.now()) {
            return Some(self.now());
        }
        let rates = self.rates.lock().unwrap_or_else(|p| p.into_inner());
        let speed = |i: usize| rates[i].unwrap_or(0.0);
        let left = (0..self.hosts.len()).filter(|i| !failed.contains(i));
        left.max_by(|&a, &b| (usable(a), speed(a)).partial_cmp(&(usable(b), speed(b))).unwrap_or(std::cmp::Ordering::Equal).then(b.cmp(&a)))
    }

    pub(super) fn change(&self, s: &Shared<'_>, to: usize, sure: bool, why: &str) {
        self.sure.store(sure, Ordering::Release);
        let from = self.current.swap(to, Ordering::AcqRel);
        let line = if from == to { format!("download source: {} ({why})", self.hosts[to]) } else { format!("download source: {} instead of {} ({why})", self.hosts[to], self.hosts[from]) };
        crate::logfile::write(&line);
        (s.log)(&line);
    }

    /// `host` had a file, or lacked it. True: it lacks too many.
    fn lacks(&self, s: &Shared<'_>, host: usize, lacks: bool) -> bool {
        let mut lacked = self.lacked.lock().unwrap_or_else(|p| p.into_inner());
        let (share, before) = lacked[host];
        let share = share * (1.0 - LAST) + if lacks { LAST } else { 0.0 };
        let out = share > LACKS;
        lacked[host] = (if out { 0.0 } else { share }, before || out);
        drop(lacked);
        if out {
            s.health.leave_out(&self.hosts[host]);
            (s.log)(&format!("{} is left out for {} s: it lacks many files", self.hosts[host], s.opts.mirror_cooldown.as_secs()));
        }
        out
    }

    /// Race `among` with real files, others each time; the rates are kept.
    pub(super) fn measure(&self, s: &Shared<'_>, among: &[usize], limit: Duration) -> (Option<usize>, String) {
        let turn = self.turn.fetch_add(1, Ordering::Relaxed);
        let step = self.pieces.len().div_ceil(ASKED);
        let pieces: Vec<Piece> = (0..self.pieces.len().min(ASKED)).map(|i| self.pieces[(turn + i * step) % self.pieces.len()].clone()).collect();
        let hosts: Vec<String> = among.iter().map(|&i| self.hosts[i].clone()).collect();
        let policy = ChoicePolicy { limit, ..self.policy };
        let tried = race(&hosts, &pieces, &policy, &|| s.progress.cancelled());
        let mut rates = self.rates.lock().unwrap_or_else(|p| p.into_inner());
        for (&i, t) in among.iter().zip(&tried) {
            rates[i] = t.rate;
            if t.complete {
                s.health.succeeded(&self.hosts[i]);
            }
            if t.error.as_ref().is_some_and(host_level) {
                s.health.failed(&self.hosts[i], t.error.as_ref().expect("just seen"));
            }
        }
        (winner(&tried).map(|i| among[i]), describe(&hosts, &tried))
    }

    /// Before the first transfer: the host measured moments ago for another
    /// file of this operation, else a race.
    pub(super) fn start(&self, s: &Shared<'_>) {
        let piece = self.pieces.iter().filter_map(|p| p.1).min().unwrap_or(0).min(self.policy.piece);
        let known = s.health.chosen().filter(|(_, measured)| self.little || *measured >= piece).map(|(host, _)| host);
        let known = known.or_else(|| s.health.answered().filter(|_| self.little)).and_then(|host| self.hosts.iter().position(|h| *h == host));
        if let Some(i) = known.filter(|&i| !s.health.cooling(&self.hosts[i])) {
            self.current.store(i, Ordering::Release);
            (s.log)(&format!("download source: {} (known a moment ago)", self.hosts[i]));
            return;
        }
        let all: Vec<usize> = (0..self.hosts.len()).collect();
        let (best, words) = self.measure(s, &all, self.policy.limit);
        self.current.store(best.unwrap_or(0), Ordering::Release);
        match best {
            Some(best) => {
                s.health.set_chosen(&self.hosts[best], piece);
                self.change(s, best, true, &words);
            }
            None => (s.log)(&format!("download source: no host answered ({words})")),
        }
    }

    /// The present host is out: take the fastest of the others.
    pub(super) fn replace(&self, s: &Shared<'_>, lost: usize, why: &str) {
        let _one = self.changing.lock().unwrap_or_else(|p| p.into_inner());
        if self.now() != lost || !s.health.cooling(&self.hosts[lost]) {
            return;
        }
        let among: Vec<usize> = (0..self.hosts.len()).filter(|&i| i != lost && !s.health.cooling(&self.hosts[i])).collect();
        if among.is_empty() {
            return;
        }
        if let (Some(best), words) = self.measure(s, &among, self.policy.limit) {
            self.change(s, best, true, &format!("{why}; {words}"));
        }
    }

    /// A transfer broke off. True: the host is out for a while.
    fn strike(&self, s: &Shared<'_>, host: usize, err: &anyhow::Error) -> bool {
        // Wrong bytes: nothing more from there for now.
        let wrong = kind_of(err) == Kind::Integrity;
        if !wrong && (!host_level(err) || self.strikes[host].fetch_add(1, Ordering::AcqRel) + 1 < STRIKES) {
            return false;
        }
        self.strikes[host].store(0, Ordering::Release);
        s.health.leave_out(&self.hosts[host]);
        (s.log)(&format!("{} is left out for {} s: {err:#}", self.hosts[host], s.opts.mirror_cooldown.as_secs()));
        true
    }

    /// One file, from the present host, and from the others if it fails there.
    pub(super) fn fetch(&self, s: &Shared<'_>, item: &Item) -> Result<()> {
        let (blob, name) = (&item.blob, hex_hash(&item.blob.sha256));
        let (mut failed, mut again, mut pass) = (Vec::new(), true, 0u32);
        loop {
            if s.progress.cancelled() {
                return Err(fail(Kind::Cancelled, "download cancelled"));
            }
            let Some(host) = self.host_for(&s.health, &failed) else {
                unreachable!("`failed` never holds every host");
            };
            let url = join_url(&self.hosts[host], &item.rel);
            let (mut delivered, unused) = (0, AtomicU64::new(0));
            let ctx = AttemptCtx { primary: false, how: Use::Normal, probe_started: Instant::now(), probe_bytes: &unused, chosen: Some((self, host, host == self.now())) };
            self.busy[host].fetch_add(1, Ordering::AcqRel);
            let result = {
                let _busy = Busy(&self.busy[host]);
                fetch_once(s, &url, blob, &mut delivered, &ctx)
            };
            let err = match result {
                Ok(n) => {
                    self.strikes[host].store(0, Ordering::Release);
                    s.health.succeeded(&self.hosts[host]);
                    self.lacks(s, host, false);
                    s.bytes.fetch_add(n, Ordering::Relaxed);
                    (s.log)(&format!("fetched {name} {n} {url}"));
                    return Ok(());
                }
                Err(e) if is_fatal(&e) => return Err(e),
                Err(e) if moved(&e) => {
                    (s.log)(&format!("{url}: {e:#} after {delivered} bytes"));
                    continue;
                }
                Err(e) => e,
            };
            (s.log)(&format!("failed {url} after {delivered} bytes: {err:#}"));
            if missing(&err) {
                // No pause and no ban: the next host is asked at once.
                if self.lacks(s, host, true) {
                    self.replace(s, host, "it lacks many files");
                }
                failed.push(host);
                if failed.len() < self.hosts.len() {
                    continue;
                }
                failed.pop();
            }
            s.progress.note_retry(&format!("blob {name}"));
            if self.strike(s, host, &err) {
                self.replace(s, host, "the last one failed");
            } else if again && kind_of(&err) == Kind::Network && host_level(&err) && delivered >= productive_bytes(blob.stored_length) {
                // It was moving: once more from the same host.
                again = false;
                continue;
            }
            failed.push(host);
            again = true;
            if failed.len() < self.hosts.len() {
                continue;
            }
            // Every host failed: a pause, then all of them again.
            pass += 1;
            if pass >= s.opts.attempts_per_mirror.max(1) || kind_of(&err) == Kind::Integrity {
                return Err(fail(kind_of(&err), format!("blob {name}: all hosts failed: {err:#}")));
            }
            if !crate::remote::sleep_unless_cancelled(backoff(s.opts, pass - 1), Some(s.progress)) {
                return Err(fail(Kind::Cancelled, "download cancelled"));
            }
            failed.clear();
        }
    }
}
