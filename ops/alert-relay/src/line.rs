//! What one line from the game host says.
//!
//! The lines are `journalctl -o short-unix` entries of the server's unit, and
//! the probe lines that [`crate::source`] adds. Anything else is `Ignored`,
//! and a line that is cut short or changed is `Unreadable`, never a guess.

use std::collections::HashMap;

use crate::reason::Reason;

pub const PROBE_MARK: &str = "XLQY-PROBE ";
const STATS_MARK: &str = "game thread stats for the last period";
const WORKERS_MARK: &str = "worker jobs of the last minute;";

/// What `journalctl --grep` lets through on the game host. The level is
/// checked again here, since a name in an info line may contain these words.
pub const REMOTE_GREP: &str =
    "WARN|ERROR|game thread stats for|worker jobs of the last|panicked at|^Error: |Main process exited";

/// The game thread's numbers of one minute.
#[derive(Debug, Clone, PartialEq)]
pub struct Stats {
    pub frames: f64,
    pub longest_work_secs: f64,
    pub latest_frame_secs: f64,
    pub online: f64,
    /// The numbers an older or newer server may leave out.
    pub works: Option<f64>,
    pub maps: Option<f64>,
    pub npcs: Option<f64>,
    pub floor_items: Option<f64>,
    pub instances: Option<f64>,
    pub worker_jobs: Option<f64>,
    pub npc_routes: Option<f64>,
}

/// The helper threads' numbers of one minute.
#[derive(Debug, Clone, PartialEq)]
pub struct Workers {
    pub jobs: f64,
    pub half_wait_secs: f64,
    pub most_wait_secs: f64,
    pub longest_wait_secs: f64,
    pub failed: f64,
    pub late: f64,
    pub refused: f64,
    pub clients_refused: f64,
}

/// The game host at one moment. What could not be read is `None`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Probe {
    /// The game host's clock, unix seconds.
    pub now: f64,
    pub service_active: Option<bool>,
    pub pid: Option<u32>,
    pub restarts: Option<f64>,
    pub service_memory: Option<f64>,
    pub memory_total: Option<f64>,
    pub memory_available: Option<f64>,
    pub swap_total: Option<f64>,
    pub swap_free: Option<f64>,
    pub disk_size: Option<f64>,
    pub disk_free: Option<f64>,
    pub load1: Option<f64>,
    /// When the save file was last written, unix seconds.
    pub save_written: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Said {
    Stats(Stats),
    Workers(Workers),
    Trouble { error: bool, reason: Reason },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Line {
    Probe(Probe),
    Journal { micros: u64, pid: Option<u32>, said: Said },
    Ignored,
    Unreadable,
}

pub fn parse(raw: &str) -> Line {
    let text = without_colours(raw);
    if let Some(at) = text.find(PROBE_MARK) {
        // Two writers share the pipe; a probe that starts inside another
        // line has cost us that line, but is whole itself.
        return probe(&text[at + PROBE_MARK.len()..]).map_or(Line::Unreadable, Line::Probe);
    }
    let Some((micros, source, message)) = entry(&text) else {
        return Line::Ignored;
    };
    let said = if message.contains(STATS_MARK) {
        stats(message).map(Said::Stats)
    } else if message.contains(WORKERS_MARK) {
        workers(message).map(Said::Workers)
    } else {
        match trouble(message) {
            Some(said) => Some(said),
            None => return Line::Ignored,
        }
    };
    match said {
        Some(said) => Line::Journal { micros, pid: pid(source), said },
        None => Line::Unreadable,
    }
}

/// `1798266362.847659 host server[330733]: message`
fn entry(text: &str) -> Option<(u64, &str, &str)> {
    let (time, rest) = text.split_once(' ')?;
    let (_host, rest) = rest.split_once(' ')?;
    let (source, message) = rest.split_once(": ")?;
    let (secs, fraction) = time.split_once('.')?;
    if fraction.len() != 6 {
        return None;
    }
    let micros = secs.parse::<u64>().ok()?.checked_mul(1_000_000)? + fraction.parse::<u64>().ok()?;
    Some((micros, source, message))
}

/// The process id in `server[330733]`; none for systemd's own lines.
fn pid(source: &str) -> Option<u32> {
    if source.starts_with("systemd") {
        return None;
    }
    source.split_once('[')?.1.strip_suffix(']')?.parse().ok()
}

fn trouble(message: &str) -> Option<Said> {
    let mut words = message.split_whitespace();
    let error = match (words.next()?, words.next()) {
        (_, Some("ERROR")) => true,
        (_, Some("WARN")) => false,
        // What does not come from the log itself: a panic, the end of
        // `main`, and systemd about the process.
        ("Error:", _) => return Some(Said::Trouble { error: true, reason: Reason::ProcessExit }),
        _ if message.contains("panicked at ") && message.starts_with("thread ") => true,
        _ if message.contains(".service: Main process exited") => true,
        _ => return None,
    };
    Some(Said::Trouble { error, reason: Reason::of(message) })
}

fn stats(message: &str) -> Option<Stats> {
    let fields = Fields::of(message);
    Some(Stats {
        frames: fields.number("frames")?,
        longest_work_secs: fields.number("longest_work_us")? / 1e6,
        latest_frame_secs: fields.number("latest_frame_us")? / 1e6,
        online: fields.number("online")?,
        works: fields.number("works"),
        maps: fields.number("maps"),
        npcs: fields.number("npcs"),
        floor_items: fields.number("floor_items"),
        instances: fields.number("instances"),
        worker_jobs: fields.number("worker_jobs"),
        npc_routes: fields.number("npc_routes"),
    })
}

fn workers(message: &str) -> Option<Workers> {
    let fields = Fields::of(message);
    Some(Workers {
        jobs: fields.number("jobs")?,
        half_wait_secs: fields.duration("half")?,
        most_wait_secs: fields.duration("most")?,
        longest_wait_secs: fields.duration("longest")?,
        failed: fields.number("failed")?,
        late: fields.number("late")?,
        refused: fields.number("refused")?,
        clients_refused: fields.number("clients_refused")?,
    })
}

fn probe(text: &str) -> Option<Probe> {
    let fields = Fields::of(text);
    // The last field: without it the line was cut.
    if fields.0.get("end") != Some(&"1") {
        return None;
    }
    let kib = |key| fields.number(key).map(|kib| kib * 1024.0);
    let state = fields.0.get("ActiveState").copied();
    Some(Probe {
        now: fields.number("now")?,
        service_active: state.map(|state| state == "active"),
        pid: fields.0.get("MainPID").and_then(|pid| pid.parse().ok()).filter(|&pid| pid != 0),
        restarts: fields.number("NRestarts"),
        service_memory: fields.number("MemoryCurrent"),
        memory_total: kib("mem_total"),
        memory_available: kib("mem_available"),
        swap_total: kib("swap_total"),
        swap_free: kib("swap_free"),
        disk_size: kib("disk_size"),
        disk_free: kib("disk_free"),
        load1: fields.number("load1"),
        save_written: fields.number("save_written"),
    })
}

/// The `key=value` words of a line.
struct Fields<'a>(HashMap<&'a str, &'a str>);

impl<'a> Fields<'a> {
    fn of(text: &'a str) -> Self {
        Self(text.split_whitespace().filter_map(|word| word.split_once('=')).collect())
    }

    /// A finite number that is not negative; systemd's `[not set]` is none.
    fn number(&self, key: &str) -> Option<f64> {
        let text = self.0.get(key)?;
        if !text.starts_with(|first: char| first.is_ascii_digit()) {
            return None;
        }
        text.parse().ok().filter(|number: &f64| number.is_finite())
    }

    /// Rust's debug form of a duration: `0ns`, `56.215µs`, `1.7ms`, `2s`.
    fn duration(&self, key: &str) -> Option<f64> {
        let text = self.0.get(key)?;
        let unit = text.find(|c: char| !c.is_ascii_digit() && c != '.')?;
        let scale = match &text[unit..] {
            "ns" => 1e-9,
            "µs" => 1e-6,
            "ms" => 1e-3,
            "s" => 1.0,
            _ => return None,
        };
        Some(text[..unit].parse::<f64>().ok()? * scale)
    }
}

/// The server colours its log also when nobody sees it.
fn without_colours(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("\u{1b}[") {
        plain.push_str(&rest[..at]);
        let code = &rest[at + 2..];
        rest = match code.find(|c: char| c.is_ascii_alphabetic()) {
            Some(end) => &code[end + 1..],
            None => "",
        };
    }
    plain.push_str(rest);
    plain
}
