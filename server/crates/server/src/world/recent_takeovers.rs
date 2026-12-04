//! Recent account takeovers, which guard against a legacy client's
//! automatic reconnect taking the account back.

use std::collections::HashMap;
use std::time::Duration;

use tokio::time::Instant;

/// How long after a takeover a legacy client may not take the account back:
/// longer than its whole automatic reconnect sequence (about 31 s).
pub(crate) const LEGACY_RECONNECT_GUARD: Duration = Duration::from_secs(60);

/// When each account was last taken over (only entries younger than
/// [`LEGACY_RECONNECT_GUARD`] matter; older ones are pruned on insert).
#[derive(Debug, Default)]
pub(crate) struct RecentTakeovers(HashMap<String, Instant>);

impl RecentTakeovers {
    pub(crate) fn record(&mut self, account: &str, now: Instant) {
        self.0
            .retain(|_, at| now.duration_since(*at) < LEGACY_RECONNECT_GUARD);
        self.0.insert(account.to_owned(), now);
    }

    pub(crate) fn guarded(&self, account: &str, now: Instant) -> bool {
        self.0
            .get(account)
            .is_some_and(|at| now.duration_since(*at) < LEGACY_RECONNECT_GUARD)
    }
}
