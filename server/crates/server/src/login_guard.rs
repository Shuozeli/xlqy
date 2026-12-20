//! Limits password guessing at the login screen.
//!
//! Wrong passwords are counted in memory in three ways:
//!
//! - per address and account: the one who keeps guessing one account waits,
//!   longer each time, while the owner logs in from elsewhere as usual;
//! - per address: one address trying many accounts waits. The limit is high,
//!   because players behind one carrier or campus address share it;
//! - per account: guesses spread over many addresses. Only addresses that
//!   never logged in to the account wait, so nobody can lock an owner out of
//!   the address they play from.
//!
//! A refused attempt is answered before the password hash is computed. An
//! attempt counts from the moment it starts, so parallel connections do not
//! get extra guesses. Resume tokens are random 256-bit values and are not
//! limited. Nothing is stored: a restart starts the counts again.

use std::collections::{HashMap, HashSet, VecDeque};
use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::http::HeaderMap;

/// Wrong passwords of one address on one account before it waits.
const PAIR_FAILURES: u32 = 5;
/// First wait of an address on an account; doubles up to [`PAIR_WAIT_MAX`].
const PAIR_WAIT: Duration = Duration::from_secs(60);
const PAIR_WAIT_MAX: Duration = Duration::from_secs(15 * 60);
/// A pair without attempts for this long starts again.
const PAIR_FORGET: Duration = Duration::from_secs(60 * 60);
/// Wrong passwords of one address on any account within [`WINDOW`].
const ADDRESS_FAILURES: usize = 40;
/// Wrong passwords on one account from any address within [`WINDOW`].
const ACCOUNT_FAILURES: usize = 60;
const WINDOW: Duration = Duration::from_secs(10 * 60);
/// Entries of each table before the expired and then the oldest ones go.
const MAX_ENTRIES: usize = 20_000;
/// Addresses remembered as an account's own.
const KNOWN_ADDRESSES: usize = 8;

/// Who is logging in: the address the reverse proxy saw, an IPv6 address as
/// its /64 (one subscriber). `None`: a direct connection (the local desktop
/// server); all of those count as one origin without the per-address limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub(crate) struct LoginOrigin(Option<IpAddr>);

impl LoginOrigin {
    /// The last `X-Forwarded-For` entry: the proxy in front of the server
    /// writes it, anything before it may come from the client.
    pub(crate) fn from_headers(headers: &HeaderMap) -> Self {
        let address = headers
            .get_all("x-forwarded-for")
            .iter()
            .next_back()
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.rsplit(',').next())
            .and_then(|value| value.trim().parse::<IpAddr>().ok());
        Self(address.map(|address| match address.to_canonical() {
            IpAddr::V6(v6) => IpAddr::V6((u128::from(v6) & !u128::from(u64::MAX)).into()),
            v4 => v4,
        }))
    }
}

#[derive(Clone, Copy)]
struct Pair {
    failures: u32,
    blocked_until: Option<Instant>,
    last: Instant,
}

#[derive(Default)]
struct Tables {
    pairs: HashMap<(LoginOrigin, String), Pair>,
    addresses: HashMap<LoginOrigin, VecDeque<Instant>>,
    accounts: HashMap<String, VecDeque<Instant>>,
    known: HashMap<String, VecDeque<LoginOrigin>>,
}

#[derive(Default)]
pub(crate) struct LoginGuard(Mutex<Tables>);

/// One password check that was let through. It counts as a failure until
/// [`LoginGuard::succeeded`] or [`LoginGuard::not_checked`] takes it back.
#[must_use]
pub(crate) struct Attempt {
    origin: LoginOrigin,
    account: String,
    at: Instant,
    /// The pair as it was, for [`LoginGuard::not_checked`].
    before: Option<Pair>,
}

impl LoginGuard {
    /// Start a password check, or the time to wait before the next one.
    pub(crate) fn begin(
        &self,
        origin: LoginOrigin,
        account: &str,
        now: Instant,
    ) -> Result<Attempt, Duration> {
        let mut tables = self.lock();
        tables.make_room(now);
        let key = (origin, account.to_owned());
        let before = tables
            .pairs
            .get(&key)
            .copied()
            .filter(|pair| now.saturating_duration_since(pair.last) < PAIR_FORGET);
        if let Some(until) = before.and_then(|pair| pair.blocked_until) {
            if until > now {
                return Err(until - now);
            }
        }
        if origin.0.is_some() {
            if let Some(wait) =
                window_wait(tables.addresses.get_mut(&origin), ADDRESS_FAILURES, now)
            {
                return Err(wait);
            }
            let known = tables
                .known
                .get(account)
                .is_some_and(|origins| origins.contains(&origin));
            if !known {
                if let Some(wait) =
                    window_wait(tables.accounts.get_mut(account), ACCOUNT_FAILURES, now)
                {
                    return Err(wait);
                }
            }
            tables.addresses.entry(origin).or_default().push_back(now);
            tables
                .accounts
                .entry(account.to_owned())
                .or_default()
                .push_back(now);
        }
        let failures = before.map_or(0, |pair| pair.failures) + 1;
        let blocked_until = (failures >= PAIR_FAILURES).then(|| {
            let doublings = (failures - PAIR_FAILURES).min(8);
            now + (PAIR_WAIT * 2u32.pow(doublings)).min(PAIR_WAIT_MAX)
        });
        tables.pairs.insert(
            key,
            Pair {
                failures,
                blocked_until,
                last: now,
            },
        );
        Ok(Attempt {
            origin,
            account: account.to_owned(),
            at: now,
            before,
        })
    }

    /// The password was right: the address is the account's own from now on.
    pub(crate) fn succeeded(&self, attempt: Attempt) {
        let mut tables = self.lock();
        tables.take_back(&attempt);
        tables
            .pairs
            .remove(&(attempt.origin, attempt.account.clone()));
        if attempt.origin.0.is_some() {
            let known = tables.known.entry(attempt.account).or_default();
            known.retain(|origin| *origin != attempt.origin);
            known.push_back(attempt.origin);
            if known.len() > KNOWN_ADDRESSES {
                known.pop_front();
            }
        }
    }

    /// Refused or failed before the password was looked at.
    pub(crate) fn not_checked(&self, attempt: Attempt) {
        let mut tables = self.lock();
        tables.take_back(&attempt);
        let key = (attempt.origin, attempt.account);
        match attempt.before {
            Some(pair) => tables.pairs.insert(key, pair),
            None => tables.pairs.remove(&key),
        };
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Tables> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl Tables {
    /// Remove the attempt from the two windows.
    fn take_back(&mut self, attempt: &Attempt) {
        for window in [
            self.addresses.get_mut(&attempt.origin),
            self.accounts.get_mut(&attempt.account),
        ]
        .into_iter()
        .flatten()
        {
            if let Some(index) = window.iter().position(|at| *at == attempt.at) {
                window.remove(index);
            }
        }
    }

    /// Keep every table bounded whatever names and addresses are tried.
    fn make_room(&mut self, now: Instant) {
        let recent = |at: Option<&Instant>, keep: Duration| {
            at.is_some_and(|at| now.saturating_duration_since(*at) < keep)
        };
        if self.pairs.len() >= MAX_ENTRIES {
            self.pairs
                .retain(|_, pair| recent(Some(&pair.last), PAIR_FORGET));
            drop_oldest(&mut self.pairs, |pair| Some(pair.last));
        }
        if self.addresses.len() >= MAX_ENTRIES {
            self.addresses
                .retain(|_, window| recent(window.back(), WINDOW));
            drop_oldest(&mut self.addresses, |window| window.back().copied());
        }
        if self.accounts.len() >= MAX_ENTRIES {
            self.accounts
                .retain(|_, window| recent(window.back(), WINDOW));
            drop_oldest(&mut self.accounts, |window| window.back().copied());
        }
        // Only real logins get in here: at most one entry per account.
    }
}

/// Still full after the expired entries went: drop the older half.
fn drop_oldest<K: Clone + Eq + std::hash::Hash, V>(
    table: &mut HashMap<K, V>,
    last: impl Fn(&V) -> Option<Instant>,
) {
    if table.len() < MAX_ENTRIES {
        return;
    }
    let mut ages: Vec<_> = table
        .iter()
        .map(|(key, value)| (last(value), key.clone()))
        .collect();
    ages.sort_by_key(|(at, _)| *at);
    let old: HashSet<K> = ages
        .into_iter()
        .take(MAX_ENTRIES / 2)
        .map(|(_, key)| key)
        .collect();
    table.retain(|key, _| !old.contains(key));
}

/// The wait while `window` holds `limit` failures of the last [`WINDOW`].
fn window_wait(
    window: Option<&mut VecDeque<Instant>>,
    limit: usize,
    now: Instant,
) -> Option<Duration> {
    let window = window?;
    while window
        .front()
        .is_some_and(|at| now.saturating_duration_since(*at) >= WINDOW)
    {
        window.pop_front();
    }
    (window.len() >= limit)
        .then(|| WINDOW.saturating_sub(now.saturating_duration_since(window[window.len() - limit])))
}

/// What the player reads while waiting.
pub(crate) fn wait_message(wait: Duration) -> String {
    let minutes = wait.as_secs().div_ceil(60).max(1);
    xlqy3_shared::tr!("密码输错次数太多，请{}分钟后再试", minutes)
}

#[cfg(test)]
mod tests;
