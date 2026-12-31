//! What is known about the game server right now.
//!
//! Every number has an end: when the host is lost, the server is down or was
//! started again, or the minute line stops coming, the number is *withdrawn*
//! ([`Point::value`] is `None`) and not repeated. Counters stay, because they
//! say what this relay has counted and not how the server is doing now.

use std::collections::VecDeque;

use crate::line::{Line, Probe, Said, Stats, Workers};
use crate::reason::Reason;

/// The host is lost after this long without a line. It sends a probe every
/// 30 seconds.
pub const SILENCE_SECS: f64 = 75.0;
/// A minute line is good for two and a half minutes.
const MINUTE_LINE_SECS: f64 = 150.0;
const BUCKET_SECS: f64 = 5.0;
const MINUTE_SECS: f64 = 60.0;

const LEVELS: [&str; 2] = ["warn", "error"];

#[derive(Debug, Clone, PartialEq)]
pub struct Point {
    pub labels: Vec<(&'static str, &'static str)>,
    /// `None`: there is no such number now, and the last one is not valid.
    pub value: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Metric {
    pub name: &'static str,
    pub help: &'static str,
    /// Only ever grows, from 0 at the start of the relay.
    pub counter: bool,
    pub points: Vec<Point>,
}

/// Of the game host's clock, when a minute line was written, and by whom.
#[derive(Debug, Clone)]
struct Minute<T> {
    at: f64,
    pid: Option<u32>,
    numbers: T,
}

pub struct State {
    /// The relay's clock when the host last sent a readable line.
    last_read: Option<f64>,
    connected: bool,
    /// With the relay's clock when it came.
    probe: Option<(f64, Probe)>,
    stats: Option<Minute<Stats>>,
    workers: Option<Minute<Workers>>,
    /// The newest journal entry seen; a new connection goes on after it.
    journal_micros: u64,
    /// What the connections before this one have already read.
    read_before: u64,
    /// Trouble before this moment (host clock, microseconds) is not counted:
    /// the first connection reads back to find a minute line.
    count_from: Option<u64>,
    totals: Vec<[f64; 2]>,
    save_failures: f64,
    unreadable: f64,
    /// Trouble by the host's clock, in small steps, for the last minute.
    recent: VecDeque<(u64, usize, usize, f64)>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            last_read: None,
            connected: false,
            probe: None,
            stats: None,
            workers: None,
            journal_micros: 0,
            read_before: 0,
            count_from: None,
            totals: vec![[0.0; 2]; Reason::ALL.len()],
            save_failures: 0.0,
            unreadable: 0.0,
            recent: VecDeque::new(),
        }
    }
}

impl State {
    /// Where the next connection takes up the journal, unix seconds.
    pub fn resume_at(&self) -> Option<f64> {
        (self.journal_micros > 0).then(|| self.journal_micros as f64 / 1e6)
    }

    /// Takes one line in at `now`, the relay's clock.
    pub fn take(&mut self, line: Line, now: f64) {
        match line {
            Line::Ignored => return,
            Line::Unreadable => {
                self.unreadable += 1.0;
                return;
            }
            Line::Probe(probe) => self.take_probe(probe, now),
            Line::Journal { micros, pid, said } => {
                if micros <= self.read_before {
                    return;
                }
                self.journal_micros = self.journal_micros.max(micros);
                self.take_said(micros, pid, said);
            }
        }
        self.connected = true;
        self.last_read = Some(now);
    }

    fn take_probe(&mut self, probe: Probe, now: f64) {
        self.count_from.get_or_insert((probe.now * 1e6) as u64);
        // Numbers of a server that is gone, or of the one before this.
        let gone = |pid: Option<u32>, at: f64| {
            probe.service_active == Some(false)
                || probe.pid.is_some() && pid.is_some() && pid != probe.pid && at <= probe.now
        };
        if self.stats.as_ref().is_some_and(|minute| gone(minute.pid, minute.at)) {
            self.stats = None;
        }
        if self.workers.as_ref().is_some_and(|minute| gone(minute.pid, minute.at)) {
            self.workers = None;
        }
        self.probe = Some((now, probe));
    }

    fn take_said(&mut self, micros: u64, pid: Option<u32>, said: Said) {
        let at = micros as f64 / 1e6;
        match said {
            Said::Stats(numbers) => self.stats = Some(Minute { at, pid, numbers }),
            Said::Workers(numbers) => self.workers = Some(Minute { at, pid, numbers }),
            Said::Trouble { error, reason } => {
                if self.count_from.is_none_or(|from| micros < from) {
                    return;
                }
                let (reason_at, level) = (reason.index(), usize::from(error));
                self.totals[reason_at][level] += 1.0;
                if reason == Reason::SaveFailed {
                    self.save_failures += 1.0;
                }
                let bucket = (at / BUCKET_SECS) as u64;
                match self.recent.iter_mut().rev().find(|(b, r, l, _)| (*b, *r, *l) == (bucket, reason_at, level)) {
                    Some((.., count)) => *count += 1.0,
                    None => self.recent.push_back((bucket, reason_at, level, 1.0)),
                }
                let oldest = bucket.saturating_sub((MINUTE_SECS / BUCKET_SECS) as u64 * 2);
                self.recent.retain(|(bucket, ..)| *bucket >= oldest);
            }
        }
    }

    /// The connection to the game host has ended.
    pub fn lost(&mut self) {
        self.connected = false;
        self.probe = None;
        self.stats = None;
        self.workers = None;
        self.recent.clear();
        self.read_before = self.journal_micros;
    }

    /// The host's clock at the relay's `now`, while the host answers.
    fn host_now(&self, now: f64) -> Option<f64> {
        let (came, probe) = self.probe.as_ref()?;
        Some(probe.now + (now - came).max(0.0))
    }

    pub fn is_connected(&self, now: f64) -> bool {
        self.connected && self.last_read.is_some_and(|read| now - read <= SILENCE_SECS)
    }

    /// Everything there is to say at `now`, the relay's clock.
    pub fn metrics(&self, now: f64) -> Vec<Metric> {
        let connected = self.is_connected(now);
        let host_now = self.host_now(now).filter(|_| connected);
        let probe = self.probe.as_ref().map(|(_, probe)| probe).filter(|_| connected);
        let stats = host_now.and_then(|host_now| current(&self.stats, host_now));
        let workers = host_now.and_then(|host_now| current(&self.workers, host_now));

        let of_stats = |number: fn(&Stats) -> Option<f64>| stats.and_then(number);
        let of_workers = |number: fn(&Workers) -> f64| workers.map(number);
        let of_probe = |number: fn(&Probe) -> Option<f64>| probe.and_then(number);
        let save_age = host_now
            .zip(of_probe(|p| p.save_written))
            .map(|(host_now, written)| (host_now - written).max(0.0));

        let mut metrics = vec![
            gauge("xlqy_relay_heartbeat_timestamp_seconds", "When the relay last sent anything.", Some(now)),
            gauge("xlqy_host_connected", "1 while the game host answers.", Some(f64::from(u8::from(connected)))),
            gauge("xlqy_last_read_timestamp_seconds", "When the game host last said anything.", self.last_read),
            gauge("xlqy_frames_per_minute", "World frames of the last minute; 1500 is normal.", of_stats(|s| Some(s.frames))),
            gauge("xlqy_latest_frame_seconds", "How late the latest frame of the last minute was.", of_stats(|s| Some(s.latest_frame_secs))),
            gauge("xlqy_longest_work_seconds", "Longest piece of work of the game thread in the last minute.", of_stats(|s| Some(s.longest_work_secs))),
            gauge("xlqy_works_per_minute", "Pieces of work of the game thread in the last minute.", of_stats(|s| s.works)),
            gauge("xlqy_online_players", "Players online.", of_stats(|s| Some(s.online))),
            gauge("xlqy_maps", "Maps loaded.", of_stats(|s| s.maps)),
            gauge("xlqy_npcs", "Monsters and NPCs on all maps.", of_stats(|s| s.npcs)),
            gauge("xlqy_floor_items", "Items on the ground.", of_stats(|s| s.floor_items)),
            gauge("xlqy_instances", "Dungeon instances.", of_stats(|s| s.instances)),
            gauge("xlqy_npc_routes", "Routes that NPCs walk.", of_stats(|s| s.npc_routes)),
            gauge("xlqy_worker_jobs_open", "Jobs the helper threads have not answered.", of_stats(|s| s.worker_jobs)),
            gauge("xlqy_worker_jobs_per_minute", "Jobs answered in the last minute.", of_workers(|w| w.jobs)),
            Metric {
                name: "xlqy_worker_wait_seconds",
                help: "How long jobs of the last minute waited to start: half, 99% and all of them.",
                counter: false,
                points: vec![
                    point(&[("share", "half")], of_workers(|w| w.half_wait_secs)),
                    point(&[("share", "most")], of_workers(|w| w.most_wait_secs)),
                    point(&[("share", "all")], of_workers(|w| w.longest_wait_secs)),
                ],
            },
            Metric {
                name: "xlqy_worker_troubles_per_minute",
                help: "Jobs of the last minute that went wrong.",
                counter: false,
                points: vec![
                    point(&[("kind", "failed")], of_workers(|w| w.failed)),
                    point(&[("kind", "late")], of_workers(|w| w.late)),
                    point(&[("kind", "refused")], of_workers(|w| w.refused)),
                    point(&[("kind", "client_refused")], of_workers(|w| w.clients_refused)),
                ],
            },
            gauge("xlqy_service_up", "1 while systemd says the game server is active.", of_probe(|p| p.service_active.map(|up| f64::from(u8::from(up))))),
            gauge("xlqy_service_restarts", "How often systemd restarted the server by itself.", of_probe(|p| p.restarts)),
            gauge("xlqy_service_memory_bytes", "Memory of the game server.", of_probe(|p| p.service_memory)),
            gauge("xlqy_save_age_seconds", "Time since the save file was last written.", save_age),
            gauge("xlqy_host_memory_total_bytes", "Memory of the game host.", of_probe(|p| p.memory_total)),
            gauge("xlqy_host_memory_available_bytes", "Memory that programs can still get.", of_probe(|p| p.memory_available)),
            gauge("xlqy_host_swap_total_bytes", "Swap of the game host.", of_probe(|p| p.swap_total)),
            gauge("xlqy_host_swap_free_bytes", "Free swap.", of_probe(|p| p.swap_free)),
            gauge("xlqy_host_disk_size_bytes", "Size of the disk with the save.", of_probe(|p| p.disk_size)),
            gauge("xlqy_host_disk_free_bytes", "Free space on the disk with the save.", of_probe(|p| p.disk_free)),
            gauge("xlqy_host_load1", "Load of the game host over one minute.", of_probe(|p| p.load1)),
            counter("xlqy_save_failures_total", "Log lines that say a save was not written.", self.save_failures),
            counter("xlqy_relay_unreadable_lines_total", "Lines from the host that were cut short or have changed.", self.unreadable),
        ];
        metrics.push(self.by_reason(
            "xlqy_log_lines_total",
            "Warnings and errors of the server by reason.",
            true,
            |reason, level| Some(self.totals[reason][level]),
        ));
        metrics.push(self.by_reason(
            "xlqy_log_lines_per_minute",
            "Warnings and errors of the last minute by reason.",
            false,
            |reason, level| host_now.map(|host_now| self.of_last_minute(reason, level, host_now)),
        ));
        metrics
    }

    fn of_last_minute(&self, reason: usize, level: usize, host_now: f64) -> f64 {
        let from = ((host_now - MINUTE_SECS) / BUCKET_SECS) as u64;
        let of_it = |entry: &&(u64, usize, usize, f64)| entry.0 > from && (entry.1, entry.2) == (reason, level);
        self.recent.iter().filter(of_it).map(|entry| entry.3).sum()
    }

    /// Every reason is there from the start, at 0, so that the very first
    /// error is already an increase.
    fn by_reason(
        &self,
        name: &'static str,
        help: &'static str,
        counter: bool,
        value: impl Fn(usize, usize) -> Option<f64>,
    ) -> Metric {
        let points = Reason::ALL
            .iter()
            .flat_map(|&reason| (0..LEVELS.len()).map(move |level| (reason, level)))
            .map(|(reason, level)| {
                point(&[("level", LEVELS[level]), ("reason", reason.label())], value(reason.index(), level))
            })
            .collect();
        Metric { name, help, counter, points }
    }
}

fn current<T>(minute: &Option<Minute<T>>, host_now: f64) -> Option<&T> {
    minute.as_ref().filter(|minute| host_now - minute.at <= MINUTE_LINE_SECS).map(|minute| &minute.numbers)
}

fn point(labels: &[(&'static str, &'static str)], value: Option<f64>) -> Point {
    Point { labels: labels.to_vec(), value }
}

fn gauge(name: &'static str, help: &'static str, value: Option<f64>) -> Metric {
    Metric { name, help, counter: false, points: vec![point(&[], value)] }
}

fn counter(name: &'static str, help: &'static str, value: f64) -> Metric {
    Metric { name, help, counter: true, points: vec![point(&[], Some(value))] }
}
