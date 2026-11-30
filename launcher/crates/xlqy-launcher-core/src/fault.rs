//! Crash-point injection for the scripted E2E (design §8 Phase 2 item 5).
//! `XLQY_LAUNCHER_FAULT=<point>[:<n>]` exits the process abruptly (no
//! cleanup, exit code 86) the n-th time (default 1st) `point` is reached.
//! Unset in normal use; reaching a point is otherwise a no-op.

use std::collections::HashMap;
use std::sync::Mutex;

pub const EXIT_CODE: i32 = 86;

static COUNTS: Mutex<Option<HashMap<String, u64>>> = Mutex::new(None);

pub fn hit(point: &str) {
    let Ok(spec) = std::env::var("XLQY_LAUNCHER_FAULT") else {
        return;
    };
    let (name, nth) = match spec.split_once(':') {
        Some((name, n)) => (name.to_string(), n.parse().unwrap_or(1)),
        None => (spec.clone(), 1),
    };
    if name != point {
        return;
    }
    let mut guard = COUNTS.lock().unwrap_or_else(|p| p.into_inner());
    let count = guard.get_or_insert_with(HashMap::new).entry(name).or_insert(0);
    *count += 1;
    if *count >= nth {
        eprintln!("fault injected at {point} (#{count})");
        std::process::exit(EXIT_CODE);
    }
}
