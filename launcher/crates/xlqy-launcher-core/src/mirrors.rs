//! Mirror tiers (design §4.9): **primary** mirrors (configured CDN and the
//! pointer's `base_urls`) and **backup** mirrors (optional slower fallback
//! mirrors configured at build time or in the signed pointer's
//! `backup_base_urls`).
//!
//! * Every file (blob, `keys.xsg`, channel pointer, manifest) is tried on
//!   the primaries first. A backup is used for a file only after that file
//!   failed on the primaries (their usual retries included).
//! * A primary that failed at the host level (no HTTP answer: DNS, TCP,
//!   TLS, timeout, broken body; or HTTP 5xx / 408 / 429) cools down for
//!   [`COOLDOWN`]: other files skip it and go to the next tier at once.
//!   When the cooldown is over, one caller at a time probes it again
//!   (half-open); a success ends the cooldown for everyone. A per-file
//!   answer (404 and other 4xx, or bytes that fail the signed digest) never
//!   cools a mirror down: only that file moves on.
//! * Mirrors are untrusted transport: whatever any tier serves is checked
//!   against the root keys, signatures, digests and replay state exactly
//!   as before.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::error::{kind_of, Kind};
use crate::region::{Region, RegionCell};

/// Optional built-in backup mirror URLs, `;`-separated (configured at build
/// time via `XLQY_DEFAULT_BACKUP_BASE_URL`). Empty in generic/open-source
/// builds.
pub const DEFAULT_BACKUP_BASE_URL: &str = match option_env!("XLQY_DEFAULT_BACKUP_BASE_URL") {
    Some(url) => url,
    None => "",
};

/// How long a primary that failed at the host level is skipped by other
/// files. Long enough that one primary outage does not make every worker
/// sit through its own full retry ladder (≈ 2–5 min per blob), short
/// enough that a hiccup moves at most about a minute of downloads to the
/// slow backup before the primary is probed again.
pub const COOLDOWN: Duration = Duration::from_secs(60);

/// Built-in backups for `bases`: [`DEFAULT_BACKUP_BASE_URL`] (when non-empty)
/// if `bases` are exactly the default CDN. A custom base (a test site, a
/// private mirror) gets none.
pub fn builtin_backups(bases: &[String]) -> Vec<String> {
    builtin_backups_for(bases, crate::remote::DEFAULT_BASE_URL, DEFAULT_BACKUP_BASE_URL)
}

/// `backup` is a `;`-separated list (several backup nodes, used together).
fn builtin_backups_for(bases: &[String], default_base: &str, backup: &str) -> Vec<String> {
    if !bases.is_empty() && bases.iter().all(|b| same_url(b, default_base)) {
        backup.split(';').map(str::trim).filter(|u| !u.is_empty()).map(str::to_string).collect()
    } else {
        Vec::new()
    }
}

fn same_url(a: &str, b: &str) -> bool {
    a.trim_end_matches('/') == b.trim_end_matches('/')
}

/// Primary and backup mirrors, each in order, disjoint.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tiers {
    pub primary: Vec<String>,
    pub backup: Vec<String>,
}

impl Tiers {
    /// `pinned` (the configured bases) always stay primary; `primary` URLs
    /// that are also listed as a backup become backups (so a mirror that a
    /// pointer lists in both fields, for old launchers, is still a backup
    /// here).
    pub fn build<'a>(
        pinned: impl IntoIterator<Item = &'a String>,
        primary: impl IntoIterator<Item = &'a String>,
        backup: impl IntoIterator<Item = &'a String>,
    ) -> Self {
        let pinned: Vec<String> = dedupe(pinned);
        let backup: Vec<String> = dedupe(backup)
            .into_iter()
            .filter(|b| !pinned.iter().any(|p| same_url(p, b)))
            .collect();
        let mut out = pinned;
        for p in dedupe(primary) {
            if !out.iter().any(|o| same_url(o, &p)) && !backup.iter().any(|b| same_url(b, &p)) {
                out.push(p);
            }
        }
        Self { primary: out, backup }
    }

    pub fn is_backup(&self, url: &str) -> bool {
        self.backup.iter().any(|b| b == url)
    }
}

fn dedupe<'a>(urls: impl IntoIterator<Item = &'a String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for u in urls {
        if !u.is_empty() && !u.contains('\n') && !out.iter().any(|o| same_url(o, u)) {
            out.push(u.clone());
        }
    }
    out
}

/// An HTTP status answer (attached by the default transport), so a 404 for
/// one file can be told from a host that does not answer at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HttpStatus(pub u16);

impl std::fmt::Display for HttpStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "HTTP status {}", self.0)
    }
}

impl std::error::Error for HttpStatus {}

/// True when the host answers but does not have (or give) this file: a mirror
/// that is still being filled.
pub fn missing(err: &anyhow::Error) -> bool {
    let status = err.chain().find_map(|c| c.downcast_ref::<HttpStatus>());
    status.is_some_and(|HttpStatus(code)| matches!(code, 403 | 404 | 410))
}

/// True when `err` says the mirror itself is unusable right now (cool it
/// down), false when only this file failed there.
pub fn host_level(err: &anyhow::Error) -> bool {
    // Corrupt bytes are a per-file answer; a local file error (disk, a
    // scanner holding the `.part`) says nothing about the mirror.
    if kind_of(err) == Kind::Integrity || crate::download::is_local(err) || moved(err) || reclaimed(err) {
        return false;
    }
    match err.chain().find_map(|c| c.downcast_ref::<HttpStatus>()) {
        Some(HttpStatus(code)) => *code >= 500 || *code == 408 || *code == 429,
        None => true,
    }
}

#[derive(Debug, Default)]
struct State {
    until: Option<Instant>,
    probing: bool,
}

/// Shared cooldown state of the mirrors of one operation. Clones share the
/// state: one operation (keys, pointer, manifest, blobs) passes the same
/// `Health` to every step, so a primary that failed for `keys.xsg` is not
/// tried again by the manifest and every blob worker while it cools down.
#[derive(Clone, Debug)]
pub struct Health {
    cooldown: Duration,
    state: Arc<Mutex<HashMap<String, State>>>,
    /// Is the player in mainland China (decides how an unstable primary
    /// is treated, [`Health::leave_unstable_primary`]).
    pub region: RegionCell,
    slow: Arc<SlowState>,
    /// Take the host that is fast for this player ([`crate::choice`]) instead
    /// of the primaries first; the tiers, the slow-primary policy and the
    /// region then decide nothing.
    choice: Option<crate::choice::ChoicePolicy>,
    chosen: Arc<Mutex<Option<(String, u64)>>>,
    /// Who answered the last small file (no measure of its speed).
    answered: Arc<Mutex<Option<String>>>,
}

/// When Cloudflare counts as too slow (policy rule 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlowPolicy {
    /// Sustained primary goodput (all workers) below this is "slow". The
    /// backup delivers ≈ 118–122 KB/s (measured 2026-11-25 from the US
    /// and the mirror's 1 Mbit/s egress), so a primary below 100 KB/s is
    /// slower than the backup.
    pub min_bytes_per_s: u64,
    /// For this long (the primary busy the whole time) before switching.
    pub window: Duration,
    /// After a switch, one file probes the primary this often; the primary
    /// is used again when the probe is at least `min_bytes_per_s`.
    pub reprobe: Duration,
    /// A file on a backup that would still need longer than this goes back
    /// to the primary as soon as the primary is usable again (cooldown or
    /// slow phase over), so a hiccup does not leave the install's tail on
    /// the slow backup.
    pub reclaim_after: Duration,
}

impl Default for SlowPolicy {
    fn default() -> Self {
        Self {
            min_bytes_per_s: 100_000,
            window: Duration::from_secs(12),
            reprobe: Duration::from_secs(60),
            reclaim_after: Duration::from_secs(20),
        }
    }
}

#[derive(Debug, Default)]
struct SlowInner {
    /// Primaries are slow: files go to the backup (with the reason).
    demoted: Option<String>,
    next_probe: Option<Instant>,
    probing: bool,
}

#[derive(Debug, Default)]
struct SlowState {
    policy: Mutex<SlowPolicy>,
    inner: Mutex<SlowInner>,
    /// Body bytes delivered by primaries (goodput meter).
    primary_bytes: AtomicU64,
    /// Workers currently trying a primary (requests and retry pauses).
    primary_busy: AtomicUsize,
}

/// Marker: a primary transfer was stopped because the primaries were found
/// too slow; its `.part` is kept and resumed on the backup. Never a mirror
/// failure.
#[derive(Debug)]
pub struct Moved;

impl std::fmt::Display for Moved {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("moved to another host (too slow)")
    }
}

impl std::error::Error for Moved {}

/// Marker: a backup transfer was stopped because the primary is usable
/// again; the file goes back to the primary. Never a mirror failure.
#[derive(Debug)]
pub struct Reclaimed;

impl std::fmt::Display for Reclaimed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("back to the primary (usable again)")
    }
}

impl std::error::Error for Reclaimed {}

/// True when `err` is [`Reclaimed`].
pub fn reclaimed(err: &anyhow::Error) -> bool {
    err.chain().any(|c| c.downcast_ref::<Reclaimed>().is_some())
}

/// True when `err` is [`Moved`].
pub fn moved(err: &anyhow::Error) -> bool {
    err.chain().any(|c| c.downcast_ref::<Moved>().is_some())
}

/// Decrements the busy counter on drop.
pub struct Busy<'a>(&'a AtomicUsize);

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

impl Default for Health {
    fn default() -> Self {
        Self::new(COOLDOWN)
    }
}

impl Health {
    pub fn new(cooldown: Duration) -> Self {
        Self {
            cooldown,
            state: Arc::new(Mutex::new(HashMap::new())),
            region: RegionCell::default(),
            slow: Arc::new(SlowState::default()),
            choice: None,
            chosen: Arc::default(),
            answered: Arc::default(),
        }
    }

    pub fn with_choice(self, choice: Option<crate::choice::ChoicePolicy>) -> Self {
        Self { choice, ..self }
    }

    pub fn choice(&self) -> Option<crate::choice::ChoicePolicy> {
        self.choice
    }

    /// The host that this operation measured as the best, and with how many
    /// bytes: a small file says little about the speed.
    pub fn chosen(&self) -> Option<(String, u64)> {
        self.chosen.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    pub fn set_chosen(&self, url: &str, bytes: u64) {
        *self.chosen.lock().unwrap_or_else(|p| p.into_inner()) = Some((url.to_string(), bytes));
    }

    pub fn answered(&self) -> Option<String> {
        self.answered.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    pub fn set_answered(&self, url: &str) {
        *self.answered.lock().unwrap_or_else(|p| p.into_inner()) = Some(url.to_string());
    }

    /// Do not use `url` for the cooldown.
    pub fn leave_out(&self, url: &str) {
        let mut map = self.state.lock().unwrap_or_else(|p| p.into_inner());
        map.entry(url.to_string()).or_default().until = Some(Instant::now() + self.cooldown);
    }

    /// Same, with the slow-primary policy.
    pub fn with_slow_policy(self, policy: SlowPolicy) -> Self {
        *self.slow.policy.lock().unwrap_or_else(|p| p.into_inner()) = policy;
        self
    }

    pub fn slow_policy(&self) -> SlowPolicy {
        *self.slow.policy.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Policy rule 2: leave an unstable primary (timeout, reset, stall) at
    /// once when the player is in China; elsewhere keep retrying it. Waits
    /// for a pending region detection (bounded by [`crate::region::WAIT`]);
    /// unknown counts as abroad.
    pub fn leave_unstable_primary(&self) -> bool {
        self.region.wait(crate::region::WAIT) == Some(Region::China)
    }

    /// Route around cooling primaries now (China only; never waits).
    pub fn skip_cooling_primaries(&self) -> bool {
        self.region.now() == Some(Region::China)
    }

    // ----- policy rule 1: a slow primary -----

    /// Count `n` body bytes delivered by a primary.
    pub fn primary_bytes(&self, n: u64) {
        self.slow.primary_bytes.fetch_add(n, Ordering::Relaxed);
    }

    pub fn primary_bytes_total(&self) -> u64 {
        self.slow.primary_bytes.load(Ordering::Relaxed)
    }

    /// A worker starts using a primary (until the guard drops).
    pub fn primary_busy(&self) -> Busy<'_> {
        self.slow.primary_busy.fetch_add(1, Ordering::AcqRel);
        Busy(&self.slow.primary_busy)
    }

    pub fn primary_busy_now(&self) -> bool {
        self.slow.primary_busy.load(Ordering::Acquire) > 0
    }

    /// True while the primaries are switched off as too slow.
    pub fn demoted(&self) -> bool {
        self.slow.inner.lock().unwrap_or_else(|p| p.into_inner()).demoted.is_some()
    }

    /// Switch the remaining work to the backup (`reason` goes to the log).
    pub fn demote(&self, reason: &str) {
        let reprobe = self.slow_policy().reprobe;
        let mut st = self.slow.inner.lock().unwrap_or_else(|p| p.into_inner());
        if st.demoted.is_none() {
            crate::logfile::write(&format!("download source: backup mirror (primary too slow: {reason}); primary probed again in {} s", reprobe.as_secs()));
            st.demoted = Some(reason.to_string());
            st.next_probe = Some(Instant::now() + reprobe);
            st.probing = false;
        }
    }

    /// While demoted: may this caller probe the primary now? (one at a time,
    /// every [`SlowPolicy::reprobe`]).
    pub fn admit_slow_probe(&self) -> bool {
        let mut st = self.slow.inner.lock().unwrap_or_else(|p| p.into_inner());
        if st.demoted.is_none() || st.probing || st.next_probe.is_some_and(|t| Instant::now() < t) {
            return false;
        }
        st.probing = true;
        true
    }

    /// True while demoted and a probe would be admitted (no state change).
    pub fn slow_probe_due(&self) -> bool {
        let st = self.slow.inner.lock().unwrap_or_else(|p| p.into_inner());
        st.demoted.is_some() && !st.probing && st.next_probe.is_none_or(|t| Instant::now() >= t)
    }

    /// The probe's outcome: `fast` = the primary is usable again.
    pub fn slow_probe_done(&self, fast: bool, detail: &str) {
        let reprobe = self.slow_policy().reprobe;
        let mut st = self.slow.inner.lock().unwrap_or_else(|p| p.into_inner());
        st.probing = false;
        if fast {
            if st.demoted.take().is_some() {
                crate::logfile::write(&format!("download source: primary again (probe {detail})"));
            }
            st.next_probe = None;
        } else {
            crate::logfile::write(&format!("download source: staying on the backup mirror (probe {detail}); next probe in {} s", reprobe.as_secs()));
            st.next_probe = Some(Instant::now() + reprobe);
        }
    }

    /// May `url` be used now? Not while it cools down; once the cooldown is
    /// over, one caller is admitted as the probe until it reports.
    pub fn admit(&self, url: &str) -> bool {
        let mut map = self.state.lock().unwrap_or_else(|p| p.into_inner());
        let Some(st) = map.get_mut(url) else {
            return true;
        };
        match st.until {
            None => true,
            Some(until) if Instant::now() < until => false,
            Some(_) if st.probing => false,
            Some(_) => {
                st.probing = true;
                true
            }
        }
    }

    /// True while `url` would not be admitted (no state change).
    pub fn cooling(&self, url: &str) -> bool {
        let map = self.state.lock().unwrap_or_else(|p| p.into_inner());
        map.get(url).is_some_and(|st| match st.until {
            None => false,
            Some(until) => Instant::now() < until || st.probing,
        })
    }

    pub fn succeeded(&self, url: &str) {
        let mut map = self.state.lock().unwrap_or_else(|p| p.into_inner());
        map.remove(url);
    }

    /// Record a failed file at `url`; host-level failures start a cooldown.
    pub fn failed(&self, url: &str, err: &anyhow::Error) -> bool {
        let host = host_level(err);
        let mut map = self.state.lock().unwrap_or_else(|p| p.into_inner());
        let st = map.entry(url.to_string()).or_default();
        st.probing = false;
        if host {
            st.until = Some(Instant::now() + self.cooldown);
        }
        let clean = st.until.is_none();
        if clean {
            map.remove(url);
        }
        host
    }

    /// Give up an admission without an outcome (cancelled, disk full, ...).
    pub fn release(&self, url: &str) {
        let mut map = self.state.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(st) = map.get_mut(url) {
            st.probing = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::fail;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn a_local_file_error_never_cools_the_mirror_down() {
        // Arrange: a scanner held the `.part` (classified Internal, no HTTP).
        let err = anyhow::Error::new(crate::download::LocalIo)
            .context(crate::error::Failure { kind: Kind::Internal, detail: "rename x.part: busy".into() });
        let network = fail(Kind::Network, "GET x: connection reset");

        // Act
        let (local, remote) = (host_level(&err), host_level(&network));

        // Assert
        assert!(!local);
        assert!(remote);
    }

    #[test]
    fn builtin_backup_only_for_the_default_cdn() {
        // Arrange
        let default = s(&["https://dl.example.com"]);
        let custom = s(&["http://127.0.0.1:9/"]);
        let backup = "http://192.0.2.10:3000/";

        // Act
        let (a, b, empty) = (
            builtin_backups_for(&default, "https://dl.example.com/", backup),
            builtin_backups_for(&custom, "https://dl.example.com/", backup),
            builtin_backups_for(&default, "https://dl.example.com/", ""),
        );

        // Assert
        assert_eq!(a, s(&[backup]));
        assert!(b.is_empty());
        assert!(empty.is_empty());
    }

    #[test]
    fn several_builtin_backups_are_all_used() {
        // Arrange
        let default = s(&["https://dl.example.com/"]);
        let list = "http://192.0.2.10:3000/; https://mirror.example.net/dist/";

        // Act
        let got = builtin_backups_for(&default, "https://dl.example.com/", list);

        // Assert
        assert_eq!(got, s(&["http://192.0.2.10:3000/", "https://mirror.example.net/dist/"]));
    }

    #[test]
    fn a_url_listed_as_backup_is_never_primary_unless_configured() {
        // Arrange
        let pinned = s(&["https://cdn/"]);
        let primary = s(&["https://cdn", "http://mirror/", "https://other/"]);
        let backup = s(&["http://mirror/", "https://cdn/"]);

        // Act
        let tiers = Tiers::build(&pinned, &primary, &backup);

        // Assert
        assert_eq!(tiers.primary, s(&["https://cdn/", "https://other/"]));
        assert_eq!(tiers.backup, s(&["http://mirror/"]));
    }

    #[test]
    fn a_404_does_not_cool_the_mirror_down_but_a_timeout_does() {
        // Arrange
        let health = Health::new(Duration::from_secs(60));
        let not_found = anyhow::Error::new(HttpStatus(404)).context("GET x");
        let timeout = fail(Kind::Network, "GET y: timeout: connect");

        // Act
        let a = health.failed("https://a/", &not_found);
        let b = health.failed("https://b/", &timeout);

        // Assert
        assert!(!a && health.admit("https://a/"));
        assert!(b && !health.admit("https://b/"));
    }

    #[test]
    fn after_the_cooldown_one_probe_is_admitted_at_a_time() {
        // Arrange
        let health = Health::new(Duration::ZERO);
        health.failed("https://a/", &fail(Kind::Network, "reset"));

        // Act
        let first = health.admit("https://a/");
        let second = health.admit("https://a/");
        health.succeeded("https://a/");
        let after = health.admit("https://a/");

        // Assert
        assert_eq!((first, second, after), (true, false, true));
    }
}
