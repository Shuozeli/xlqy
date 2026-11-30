//! Retry policy for package fetches. A missing file (404) is a fact about
//! the package and fails at once; a network error or a server error may be
//! transient and is retried a bounded number of times with growing delays.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    /// HTTP 2xx with a body.
    Ok,
    /// HTTP 404/410: the package does not have this file.
    Missing,
    /// HTTP 408/429/5xx or a network failure.
    Transient,
    /// Any other status: the request itself is wrong; retrying cannot help.
    Rejected,
}

pub fn classify(status: Option<u16>) -> Outcome {
    match status {
        None => Outcome::Transient,
        Some(200..=299) => Outcome::Ok,
        Some(404 | 410) => Outcome::Missing,
        Some(408 | 429 | 500..=599) => Outcome::Transient,
        Some(_) => Outcome::Rejected,
    }
}

/// Delays before the second to sixth attempt. Each retry may move to a
/// mirror origin (`origins`), so a flaky CDN path gets enough attempts to
/// reach the fallback (about 15 s of waiting in all, plus the deadlines).
pub const DELAYS_MS: [u32; 5] = [250, 1_000, 2_000, 4_000, 8_000];

/// The wait before attempt `attempt + 1` after `attempt` failed with
/// `outcome`; `None` stops retrying.
pub fn next_delay(outcome: Outcome, attempt: usize) -> Option<u32> {
    match outcome {
        Outcome::Transient => DELAYS_MS.get(attempt).copied(),
        Outcome::Ok | Outcome::Missing | Outcome::Rejected => None,
    }
}
