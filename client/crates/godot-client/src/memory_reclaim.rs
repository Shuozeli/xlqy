//! What the phone client gives back, and when.
//!
//! Every picture, sheet and sound is decoded again from the APK when it is
//! needed, so a cache only has to hold what is on screen and what was there a
//! moment ago. Each cache has a byte budget; on top of it:
//!
//! - a texture nothing asked for during [`IDLE`] is dropped, under budget or not;
//! - while the device is short of memory the texture budget shrinks;
//! - in the background everything not on screen goes at once, because Android
//!   ends the largest background apps first.

use std::collections::HashMap;
use std::hash::Hash;
use std::time::{Duration, Instant};

/// Texture budget in normal play. A city view holds ~110 background tiles and
/// ~50 map objects, several animated over many frames: at 64 MiB those frames
/// were evicted and decoded again every animation cycle, and 128 MiB was
/// already full in dense 杭州城 spots. `PHONE_WORLD_SCALE` (0.75) shows
/// 1/0.75² ≈ 1.8x the world area, so the budget grows by half again.
pub const TEXTURE_BUDGET: usize = 192 * 1024 * 1024;
/// Texture budget while the device is short of memory.
pub const LOW_MEMORY_TEXTURE_BUDGET: usize = 96 * 1024 * 1024;
/// How long a texture nobody asks for is kept.
pub const IDLE: Duration = Duration::from_secs(60);
/// How often idle textures and the device's free memory are looked at.
const SWEEP_EVERY: Duration = Duration::from_secs(5);

/// When a cached texture was last asked for, and its decoded size.
#[derive(Clone, Copy, Debug)]
pub struct Use {
    pub bytes: usize,
    pub tick: u64,
    pub at: Instant,
}

/// The entries to drop: every one idle for [`IDLE`], then the least recently
/// used until the rest fit in `budget`. An entry used on `oldest_kept_tick` or
/// later is on screen and stays, whatever the budget says.
pub fn victims<K: Clone + Eq + Hash>(
    entries: impl Iterator<Item = (K, Use)>,
    budget: usize,
    oldest_kept_tick: u64,
    now: Instant,
) -> Vec<K> {
    let mut total = 0;
    let mut droppable: Vec<(K, Use)> = Vec::new();
    for (key, used) in entries {
        total += used.bytes;
        if used.tick < oldest_kept_tick {
            droppable.push((key, used));
        }
    }
    droppable.sort_unstable_by_key(|(_, used)| used.tick);
    let mut out = Vec::new();
    for (key, used) in droppable {
        if total <= budget && now.saturating_duration_since(used.at) < IDLE {
            // Sorted by age: everything after this one is younger.
            break;
        }
        total -= used.bytes;
        out.push(key);
    }
    out
}

/// `(MemAvailable, MemTotal)` in KiB from `/proc/meminfo`.
fn parse_meminfo(text: &str) -> Option<(u64, u64)> {
    let fields: HashMap<&str, u64> = text
        .lines()
        .filter_map(|line| {
            let (name, rest) = line.split_once(':')?;
            Some((name, rest.split_whitespace().next()?.parse().ok()?))
        })
        .collect();
    Some((*fields.get("MemAvailable")?, *fields.get("MemTotal")?))
}

/// Short of memory below a tenth of the device's total, and until an eighth is
/// free again, so a value near the line does not flip the budget back and forth.
fn is_low(was_low: bool, available: u64, total: u64) -> bool {
    available < total / if was_low { 8 } else { 10 }
}

/// Looks at the device every [`SWEEP_EVERY`].
#[derive(Default)]
pub struct MemoryWatch {
    looked_at: Option<Instant>,
    low: bool,
}

impl MemoryWatch {
    /// `true` when a sweep is due; updates [`Self::is_low`].
    pub fn due(&mut self, now: Instant) -> bool {
        if self
            .looked_at
            .is_some_and(|at| now.saturating_duration_since(at) < SWEEP_EVERY)
        {
            return false;
        }
        self.looked_at = Some(now);
        // Only Linux and Android have the file; elsewhere memory is never low.
        if let Some((available, total)) = std::fs::read_to_string("/proc/meminfo")
            .ok()
            .as_deref()
            .and_then(parse_meminfo)
        {
            self.low = is_low(self.low, available, total);
        }
        true
    }

    pub fn is_low(&self) -> bool {
        self.low
    }

    pub fn texture_budget(&self) -> usize {
        if self.low {
            LOW_MEMORY_TEXTURE_BUDGET
        } else {
            TEXTURE_BUDGET
        }
    }
}

#[cfg(test)]
#[path = "memory_reclaim_tests.rs"]
mod tests;
