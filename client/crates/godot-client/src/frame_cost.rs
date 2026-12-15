//! Where a frame's time goes on the main thread, for `mobile/test/perf`.
//!
//! Nothing is recorded until a test asks for it ([`start`]). While recording,
//! the E2E reports stay off: they cost more than what they would measure.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use serde_json::{json, Value};

/// Samples in microseconds for each part since the last [`take`].
static RECORDING: AtomicBool = AtomicBool::new(false);
static SAMPLES: Mutex<BTreeMap<String, Vec<u32>>> = Mutex::new(BTreeMap::new());
static LAST_FRAME: Mutex<Option<Instant>> = Mutex::new(None);
/// This frame's parts, and the parts of the late frames so far.
static FRAME: Mutex<BTreeMap<String, u32>> = Mutex::new(BTreeMap::new());
static LATE: Mutex<Vec<BTreeMap<String, u32>>> = Mutex::new(Vec::new());
const LATE_MICROS: u32 = 25_000;
const MAX_LATE: usize = 60;
/// Ten minutes at 60 fps; a run nobody reads must not grow for ever.
const MAX_SAMPLES: usize = 36_000;

pub fn recording() -> bool {
    RECORDING.load(Ordering::Relaxed)
}

pub fn start() {
    SAMPLES.lock().unwrap().clear();
    *LAST_FRAME.lock().unwrap() = None;
    FRAME.lock().unwrap().clear();
    LATE.lock().unwrap().clear();
    RECORDING.store(true, Ordering::Relaxed);
}

pub fn record(part: &str, micros: u32) {
    if !recording() {
        return;
    }
    *FRAME.lock().unwrap().entry(part.to_owned()).or_default() += micros;
    let mut samples = SAMPLES.lock().unwrap();
    let list = samples.entry(part.to_owned()).or_default();
    if list.len() < MAX_SAMPLES {
        list.push(micros);
    }
}

/// Time `work` as `part`.
pub fn timed<T>(part: &str, work: impl FnOnce() -> T) -> T {
    let started = Instant::now();
    let out = work();
    record(part, started.elapsed().as_micros() as u32);
    out
}

/// A frame starts: the time since the last one is what the player sees.
pub fn frame_started() {
    let now = Instant::now();
    let last = LAST_FRAME.lock().unwrap().replace(now);
    if let Some(last) = last {
        let micros = now.duration_since(last).as_micros() as u32;
        record("frame", micros);
        let parts = std::mem::take(&mut *FRAME.lock().unwrap());
        let mut late = LATE.lock().unwrap();
        if micros > LATE_MICROS && late.len() < MAX_LATE {
            late.push(parts);
        }
    }
}

fn summary(mut micros: Vec<u32>) -> Value {
    micros.sort_unstable();
    let count = micros.len();
    let at = |share: f64| f64::from(micros[((count - 1) as f64 * share) as usize]) / 1_000.0;
    let total: u64 = micros.iter().map(|it| u64::from(*it)).sum();
    json!({
        "count": count,
        "totalMs": total as f64 / 1_000.0,
        "p50": at(0.50),
        "p95": at(0.95),
        "p99": at(0.99),
        "max": at(1.0),
        "over20ms": micros.iter().filter(|it| **it > 20_000).count(),
        "over33ms": micros.iter().filter(|it| **it > 33_400).count(),
    })
}

/// Everything recorded since [`start`], and an end to it.
pub fn stop() -> Value {
    RECORDING.store(false, Ordering::Relaxed);
    let samples = std::mem::take(&mut *SAMPLES.lock().unwrap());
    let mut out: serde_json::Map<String, Value> = samples
        .into_iter()
        .filter(|(_, list)| !list.is_empty())
        .map(|(part, list)| (part, summary(list)))
        .collect();
    out.insert("late".into(), json!(*LATE.lock().unwrap()));
    out.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_summary_counts_the_late_frames() {
        // Arrange
        let micros = vec![16_000, 16_500, 17_000, 25_000, 50_000];

        // Act
        let out = summary(micros);

        // Assert
        assert_eq!(out["count"], 5);
        assert_eq!(out["p50"], 17.0);
        assert_eq!(out["max"], 50.0);
        assert_eq!(out["over20ms"], 2);
        assert_eq!(out["over33ms"], 1);
    }
}
