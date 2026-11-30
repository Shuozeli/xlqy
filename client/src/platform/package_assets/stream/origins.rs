//! Which static origin serves the next asset request. The page's own origin
//! (the CDN) comes first; the page may name mirror origins
//! (`xlqy-mirror-bases`) that serve the same tree. A failed attempt moves to
//! the next origin, a request that succeeded on a mirror makes later
//! requests start there for a while (so a broken CDN path is not retried
//! for every file), and after `RETURN_TO_PRIMARY_MS` requests try the
//! primary again: mirrors are a fallback, not a second CDN.

use super::retry::Outcome;

/// How long a mirror stays preferred after it answered.
pub const RETURN_TO_PRIMARY_MS: u64 = 120_000;
/// Request deadline: a fixed allowance plus the expected size at this rate.
const DEADLINE_BASE_MS: u64 = 20_000;
const DEADLINE_UNKNOWN_MS: u64 = 30_000;
const DEADLINE_MAX_MS: u64 = 300_000;
const SLOWEST_BYTES_PER_SECOND: u64 = 24 * 1024;

/// The mirror bases of a page meta: comma-separated absolute http(s) URLs.
pub fn parse_mirrors(content: Option<&str>) -> Vec<String> {
    content
        .unwrap_or_default()
        .split(',')
        .map(|base| base.trim().trim_end_matches('/'))
        .filter(|base| base.starts_with("https://") || base.starts_with("http://"))
        .map(str::to_owned)
        .collect()
}

/// The whole-request deadline (headers and body) for a file of `expected` bytes.
pub fn deadline_ms(expected: Option<u64>) -> u32 {
    let ms = match expected {
        None => DEADLINE_UNKNOWN_MS,
        Some(bytes) => {
            DEADLINE_BASE_MS.saturating_add(bytes.saturating_mul(1000) / SLOWEST_BYTES_PER_SECOND)
        }
    };
    ms.min(DEADLINE_MAX_MS) as u32
}

#[derive(Clone, Debug)]
pub struct Origins {
    bases: Vec<String>,
    /// The mirror that answered last and since when.
    preferred: Option<(usize, u64)>,
}

impl Origins {
    pub fn new(primary: &str, mirrors: &[String]) -> Self {
        let mut bases = vec![primary.trim_end_matches('/').to_owned()];
        for mirror in mirrors {
            let mirror = mirror.trim_end_matches('/');
            if !bases.iter().any(|base| base == mirror) {
                bases.push(mirror.to_owned());
            }
        }
        Self {
            bases,
            preferred: None,
        }
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.bases.len()
    }

    pub fn base(&self, index: usize) -> &str {
        &self.bases[index % self.bases.len()]
    }

    /// The origin of attempt `attempt` (0 = first) of a request started at `now`.
    pub fn pick(&self, attempt: usize, now: u64) -> usize {
        let start = match self.preferred {
            Some((index, since)) if now.saturating_sub(since) < RETURN_TO_PRIMARY_MS => index,
            _ => 0,
        };
        (start + attempt) % self.bases.len()
    }

    /// Origin `index` answered a request at `now`.
    pub fn succeeded(&mut self, index: usize, now: u64) {
        self.preferred = (index != 0).then_some((index, now));
    }

    /// A 404 from a mirror (not yet updated, or not holding the file) is
    /// tried on the other origins; only the primary's 404 is final.
    pub fn outcome_for_retry(&self, index: usize, outcome: Outcome) -> Outcome {
        if outcome == Outcome::Missing && index != 0 && self.bases.len() > 1 {
            return Outcome::Transient;
        }
        outcome
    }
}
