//! Fetch and verify the signed chain (design §3.3–§3.5):
//! root keys -> `v1/keys.xsg` -> `v1/channels/<c>.xsg` -> manifest.
//! Mutable files get a random query (edge-cache bypass); replay and rollback
//! are rejected through `xlqy_dist_core::trust::TrustState`.
//!
//! Every request is retried in rounds over all bases ([`RetryPolicy`]); a
//! slow link is never declared offline after one short timeout. Backup
//! mirrors ([`crate::mirrors`]) join the rounds only after the primaries
//! failed `primary_rounds` times (at once while a primary cools down), so a
//! Cloudflare TLS timeout during 检查更新 ends on the backup, not as 离线. The
//! start-up check ([`fetch_pointer_with`]) needs only `keys.xsg` and the
//! pointer (< 2 KB); the manifest (≈ 5 MB for the game) is fetched when
//! installing, or read from the local copy of an installed version.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use xlqy_dist_core::channel_codec::{decode_channel, decode_keyset};
use xlqy_dist_core::envelope::{open, TrustedKeys, CHANNEL_TYPE, KEYSET_TYPE, MANIFEST_TYPE};
use xlqy_dist_core::manifest_codec::decode_manifest;
use xlqy_dist_core::model::{ChannelEntry, ChannelPointer, KeySet, Manifest, Platform, Product};
use xlqy_dist_core::store::manifest_rel_path;
use xlqy_dist_core::trust::TrustState;
use xlqy_dist_core::{hex_hash, sha256, Hash};

use crate::error::{fail, kind_of, Classify, Kind};
use crate::mirrors::{Health, Tiers};
use crate::progress::Progress;
use crate::transport::{join_url, nonce_query, Transport};

/// Default CDN base URL (overridable at build time via `XLQY_DEFAULT_BASE_URL`).
pub const DEFAULT_BASE_URL: &str = match option_env!("XLQY_DEFAULT_BASE_URL") {
    Some(url) if !url.is_empty() => url,
    _ => "https://dl.example.com/",
};
/// Upper bound for keys.xsg and channel pointers.
pub const MAX_SMALL_FILE: u64 = 1024 * 1024;

#[derive(Clone, Debug)]
pub struct Release {
    pub keyset: KeySet,
    pub pointer: ChannelPointer,
    pub entry: ChannelEntry,
    pub manifest: Manifest,
    /// Signed manifest file bytes (stored locally on install).
    pub manifest_bytes: Vec<u8>,
    pub manifest_sha256: Hash,
    /// Where the manifest and blobs are fetched from, in order: the bases
    /// `keys.xsg` / the pointer were fetched from (configured, then
    /// remembered mirrors), then the pointer's signed `base_urls`.
    pub mirrors: Vec<String>,
    /// Backup mirrors, used for a file only after it failed on `mirrors`
    /// (built-in / configured, remembered, then the pointer's signed
    /// `backup_base_urls`).
    pub backup_mirrors: Vec<String>,
    /// Soft expiry passed (design §7 freeze attack): warn, never block.
    pub expired: bool,
}

impl Release {
    /// Primary and backup mirrors for the manifest's blobs.
    pub fn tiers(&self) -> Tiers {
        Tiers { primary: self.mirrors.clone(), backup: self.backup_mirrors.clone() }
    }
}

/// Retries for the small signed files (keys, channel pointer, manifest).
/// One round tries every base in order; failed rounds back off
/// exponentially (with jitter) before the next one.
#[derive(Clone, Debug)]
pub struct RetryPolicy {
    pub attempts: u32,
    pub backoff_base: Duration,
    pub backoff_max: Duration,
    /// Rounds over the primaries alone before backups join (capped at
    /// `attempts - 1`, so a backup always gets at least one round).
    pub primary_rounds: u32,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            attempts: 4,
            backoff_base: Duration::from_secs(2),
            backoff_max: Duration::from_secs(16),
            primary_rounds: 2,
        }
    }
}

/// Exponential backoff with ±25 % jitter.
pub fn backoff_delay(base: Duration, max: Duration, attempt: u32) -> Duration {
    let capped = base.saturating_mul(1u32 << attempt.min(16)).min(max);
    let mut r = [0u8; 2];
    let _ = getrandom::getrandom(&mut r);
    let jitter = 0.75 + f64::from(u16::from_le_bytes(r)) / f64::from(u16::MAX) * 0.5;
    capped.mul_f64(jitter)
}

/// Sleep `d`, waking early (false) when the operation is cancelled.
pub fn sleep_unless_cancelled(d: Duration, progress: Option<&Progress>) -> bool {
    let end = Instant::now() + d;
    loop {
        if progress.is_some_and(|p| p.cancelled()) {
            return false;
        }
        let now = Instant::now();
        if now >= end {
            return true;
        }
        std::thread::sleep((end - now).min(Duration::from_millis(100)));
    }
}

/// How the signed chain is fetched.
pub struct Fetch<'a> {
    pub transport: &'a dyn Transport,
    pub policy: RetryPolicy,
    /// Retries are counted here (UI: 网络较慢，正在重试); manifest download
    /// bytes are reported as progress; cancellation is honoured.
    pub progress: Option<&'a Progress>,
    /// Signed manifests already on disk (`<root>/state/manifests`): one
    /// matching the channel entry's digest is used instead of downloading
    /// the same multi-MB file on every start (it is verified the same way).
    pub local_manifests: Option<PathBuf>,
    /// Backup mirrors for `keys.xsg` and the pointer (the pointer's own
    /// `backup_base_urls` are added for the manifest).
    pub backup_bases: Vec<String>,
    /// Cooldown state shared by the requests of this fetch.
    pub health: Health,
    /// Download the manifest (≈ 5 MB for the game) like a blob: the blob
    /// retry ladder, rounds and `.part` resume (Range where the mirror has
    /// it), in `<local_manifests>/.download`. `None` (or no
    /// `local_manifests`): in memory with [`RetryPolicy`] like the small
    /// files.
    pub manifest_download: Option<crate::download::DownloadOptions>,
}

impl<'a> Fetch<'a> {
    pub fn new(transport: &'a dyn Transport) -> Self {
        Self {
            transport,
            policy: RetryPolicy::default(),
            progress: None,
            local_manifests: None,
            backup_bases: Vec::new(),
            health: Health::default(),
            manifest_download: None,
        }
    }
}

/// Which copy of a small signed file is the newest: its version or `seq`;
/// `None` for one that is not valid or older than what was seen before.
type Rank<'r> = Option<&'r dyn Fn(&[u8]) -> Option<u64>>;

/// A body and the base that served it.
type Answer = (Vec<u8>, String);

/// What a downloaded small file must be (manifest: digest and length).
type Expect<'e> = Option<(&'e Hash, u64)>;

/// GET `rel` from the first base that answers, retrying rounds over the
/// bases per [`RetryPolicy`]: the first `primary_rounds` rounds use
/// `tiers.primary` only (unless every primary cools down), later rounds
/// append `tiers.backup`. Mirrors that cool down are skipped while another
/// candidate is left. A body that fails `expect` counts as a failed attempt
/// at that base. Returns the body and the base that served it.
///
/// When the host is chosen by its speed ([`crate::choice`]), all are asked at
/// once and `rank` picks the newest copy: a mirror that is being filled may
/// still have an old key set or channel pointer, and must neither lead back
/// to an older version nor hide a new one.
fn fetch_first(
    f: &Fetch<'_>,
    tiers: &Tiers,
    rel: &str,
    limit: u64,
    expect: Expect<'_>,
    rank: Rank<'_>,
) -> Result<(Vec<u8>, String)> {
    if tiers.primary.is_empty() && tiers.backup.is_empty() {
        return Err(fail(Kind::Config, "no download base URL configured"));
    }
    let hosts: Vec<String> = tiers.primary.iter().chain(&tiers.backup).cloned().collect();
    let choice = f.health.choice().filter(|_| crate::choice::raceable(&hosts));
    let rank = rank.filter(|_| choice.is_some());
    // A copy that `rank` refuses, for the caller to say what is wrong with it.
    let mut refused = None;
    if let (Some(policy), Some(rank)) = (choice, rank) {
        match newest_answer(f, &hosts, rel, &policy, rank)? {
            Some((found, true)) => return Ok(found),
            Some((found, false)) => refused = Some(found),
            None => {}
        }
    }
    let attempts = f.policy.attempts.max(1);
    let primary_only = if tiers.backup.is_empty() {
        attempts
    } else {
        f.policy.primary_rounds.min(attempts - 1)
    };
    let mut last: Option<anyhow::Error> = None;
    for attempt in 0..attempts {
        // Download policy ([`crate::download`]): the backup joins at once
        // when the primaries are switched off as slow, or when they failed
        // (now cooling, also from an earlier file of this operation such as
        // `keys.xsg` before the pointer) and the player is in China;
        // elsewhere after `primary_rounds`.
        let all_primaries_cool = tiers.primary.iter().all(|p| f.health.cooling(p));
        let leave = !tiers.backup.is_empty()
            && (f.health.demoted() || (all_primaries_cool && f.health.leave_unstable_primary()));
        let mut round: Vec<&String> = tiers.primary.iter().collect();
        if attempt >= primary_only || leave {
            round.extend(&tiers.backup);
        }
        let usable: Vec<&String> = if leave {
            round.iter().copied().filter(|b| !f.health.cooling(b) && !(f.health.demoted() && !tiers.is_backup(b))).collect()
        } else {
            round.clone()
        };
        let round = if usable.is_empty() { round } else { usable };
        let round = if choice.is_some() { by_choice(f, &hosts) } else { round };
        for base in round {
            let tier = if tiers.is_backup(base) { " (backup mirror)" } else { "" };
            if f.progress.is_some_and(|p| p.cancelled()) {
                return Err(fail(Kind::Cancelled, "check cancelled"));
            }
            let url = join_url(base, rel);
            let mut out = Vec::new();
            if let (Some(p), Some((_, len))) = (f.progress, expect) {
                p.reset(len, 0);
            }
            let others = choice.is_some() && hosts.iter().any(|h| h != base && !f.health.cooling(h));
            let transport = f.transport.impatient().filter(|_| others).unwrap_or(f.transport);
            let result = transport
                .fetch(&url, limit, &mut |chunk| {
                    out.extend_from_slice(chunk);
                    if expect.is_some() {
                        if let Some(p) = f.progress {
                            p.add_bytes(chunk.len() as u64);
                            if p.cancelled() {
                                return Err(fail(Kind::Cancelled, "check cancelled"));
                            }
                        }
                    }
                    Ok(())
                })
                .and_then(|_| match expect {
                    Some((sha, len)) if out.len() as u64 != len || sha256(&out) != *sha => {
                        Err(fail(
                            Kind::Integrity,
                            format!("GET {url}: digest/length mismatch ({} bytes)", out.len()),
                        ))
                    }
                    _ => Ok(()),
                });
            match result {
                Ok(()) => {
                    f.health.succeeded(base);
                    crate::logfile::write(&format!("GET {url}{tier}: {} bytes", out.len()));
                    if rank.is_some_and(|rank| rank(&out).is_none()) {
                        crate::logfile::write(&format!("GET {url}: old or not valid, asking the others"));
                        refused.get_or_insert((out, base.clone()));
                        continue;
                    }
                    return Ok((out, base.clone()));
                }
                Err(e) => {
                    let cooled = f.health.failed(base, &e);
                    crate::logfile::write(&format!(
                        "GET {url}{tier}: FAILED (attempt {}{}): {e:#}",
                        attempt + 1,
                        if cooled { ", mirror cools down" } else { "" }
                    ));
                    match kind_of(&e) {
                        Kind::Cancelled | Kind::Config => return Err(e),
                        _ => {}
                    }
                    if let Some(p) = f.progress {
                        if attempt + 1 < attempts {
                            p.note_retry(&format!("{url}: {e:#}"));
                        }
                    }
                    last = Some(e);
                }
            }
        }
        if let Some(refused) = refused.take() {
            return Ok(refused);
        }
        if attempt + 1 < attempts {
            let delay = backoff_delay(f.policy.backoff_base, f.policy.backoff_max, attempt);
            if !sleep_unless_cancelled(delay, f.progress) {
                return Err(fail(Kind::Cancelled, "check cancelled"));
            }
        }
    }
    Err(last.unwrap_or_else(|| fail(Kind::Network, "no response")))
}

/// The newest copy of a small signed file that the hosts have, all asked at
/// once ([`crate::choice::gather`]). False: only copies that `rank` refuses.
/// `None`: nobody answered.
fn newest_answer(
    f: &Fetch<'_>,
    hosts: &[String],
    rel: &str,
    policy: &crate::choice::ChoicePolicy,
    rank: &dyn Fn(&[u8]) -> Option<u64>,
) -> Result<Option<(Answer, bool)>> {
    let up: Vec<String> = hosts.iter().filter(|h| !f.health.cooling(h)).cloned().collect();
    let up = if up.is_empty() { hosts.to_vec() } else { up };
    let source = up.first() == hosts.first();
    let cancelled = || f.progress.is_some_and(|p| p.cancelled());
    let mut tried = crate::choice::gather(&up, source, rel, policy, &cancelled);
    if cancelled() {
        return Err(fail(Kind::Cancelled, "check cancelled"));
    }
    crate::logfile::write(&format!("{}: {}", rel.split('?').next().unwrap_or(rel), crate::choice::describe(&up, &tried)));
    // The first of the newest: the order of the list.
    let ranks: Vec<Option<u64>> = tried.iter().map(|t| t.complete.then(|| rank(&t.body)).flatten()).collect();
    let newest = ranks.iter().flatten().max().and_then(|best| ranks.iter().position(|r| r.as_ref() == Some(best)));
    let Some(from) = newest.or_else(|| tried.iter().position(|t| t.complete)) else {
        return Ok(None);
    };
    // Who said nothing is not waited for again soon.
    for (host, t) in up.iter().zip(&tried).filter(|_| !(source && tried[0].complete)) {
        let dead = t.error.as_ref().map_or(!t.complete, crate::mirrors::host_level);
        if dead {
            f.health.leave_out(host);
        }
    }
    f.health.set_answered(&up[from]);
    Ok(Some(((std::mem::take(&mut tried[from].body), up[from].clone()), newest.is_some())))
}

/// All hosts: the one that answered first, then the list; those that failed a
/// moment ago only when there is no other.
fn by_choice<'h>(f: &Fetch<'_>, hosts: &'h [String]) -> Vec<&'h String> {
    let first = f.health.chosen().map(|(host, _)| host).or_else(|| f.health.answered());
    let mut round: Vec<&String> = hosts.iter().collect();
    round.sort_by_key(|host| (f.health.cooling(host), Some(*host) != first.as_ref()));
    round
}

/// A replay/rollback rejection of a file served by a backup mirror means the
/// mirror has not synced the current release yet: still rejected, but
/// reported as a network problem (离线, the installed game starts) rather
/// than as a signature alarm. From a primary it stays a signature failure.
fn stale_backup(tiers: &Tiers, base: &str, what: &str, e: anyhow::Error) -> anyhow::Error {
    if tiers.is_backup(base) {
        crate::logfile::write(&format!("{what} from backup mirror {base} rejected (out of date): {e:#}"));
        fail(Kind::Network, format!("backup mirror {base} serves an out-of-date {what}: {e:#}"))
    } else {
        e
    }
}

/// The manifest through the blob downloader (resumable, blob retry ladder);
/// the verified bytes are read back and the download file removed.
fn download_manifest(
    f: &Fetch<'_>,
    tiers: &Tiers,
    work: &Path,
    rel: &str,
    entry: &ChannelEntry,
    opts: &crate::download::DownloadOptions,
) -> Result<Vec<u8>> {
    let fallback = Progress::default();
    let progress = f.progress.unwrap_or(&fallback);
    // Same mirror health as keys / pointer: a primary that just failed
    // them is not tried again for the manifest while it cools down.
    let opts = crate::download::DownloadOptions { seeds: Vec::new(), health: Some(f.health.clone()), ..opts.clone() };
    let log = |line: &str| crate::logfile::write(&format!("manifest: {line}"));
    let path = crate::download::download_file(
        f.transport,
        tiers,
        work,
        rel,
        &entry.manifest_sha256,
        entry.manifest_length,
        &opts,
        progress,
        &log,
    )?;
    let bytes = std::fs::read(&path).map_err(|e| fail(Kind::Integrity, format!("read {}: {e}", path.display())))?;
    let _ = std::fs::remove_file(&path);
    crate::logfile::write(&format!("GET {rel}: {} bytes (manifest)", bytes.len()));
    Ok(bytes)
}

/// The locally stored signed manifest for `entry`, if it is byte-exact.
fn local_manifest(dir: &Path, entry: &ChannelEntry) -> Option<Vec<u8>> {
    let path = dir.join(format!("{}.xsg", hex_hash(&entry.manifest_sha256)));
    let bytes = std::fs::read(path).ok()?;
    (bytes.len() as u64 == entry.manifest_length && sha256(&bytes) == entry.manifest_sha256)
        .then_some(bytes)
}

/// True when the envelope parses but none of its signatures is by a key in
/// `roots` (as opposed to a corrupt file or a bad signature by a known root).
fn signed_by_no_root(bytes: &[u8], roots: &TrustedKeys) -> bool {
    let Ok(parsed) = xlqy_dist_core::envelope::parse_unverified(bytes) else {
        return false;
    };
    let ids: Vec<[u8; 8]> = roots.keys.iter().map(xlqy_dist_core::keys::key_id).collect();
    !parsed.signatures.iter().any(|s| ids.contains(&s.key_id))
}

/// Verify the whole chain for `channel` and this `platform`. On success the
/// accepted key set / pointer are recorded in `trust` (caller persists it).
pub fn fetch_release(
    t: &dyn Transport,
    bases: &[String],
    channel: &str,
    product: Product,
    platform: Platform,
    roots: &TrustedKeys,
    trust: &mut TrustState,
) -> Result<Release> {
    fetch_release_with(&Fetch::new(t), bases, channel, product, platform, roots, trust)
}

/// The verified key set and channel pointer (no manifest yet).
#[derive(Clone, Debug)]
pub struct PointerCheck {
    pub keyset: KeySet,
    pub pointer: ChannelPointer,
    /// This product/platform's entry: build, version, manifest digest.
    pub entry: ChannelEntry,
    /// The bases the pointer was fetched from (configured, then remembered),
    /// then the pointer's signed `base_urls`: same order as keys/pointer.
    pub mirrors: Vec<String>,
    /// Backups: [`Fetch::backup_bases`], then the pointer's signed
    /// `backup_base_urls` (never one of `mirrors`).
    pub backup_mirrors: Vec<String>,
    pub expired: bool,
    release_keys: TrustedKeys,
}

/// Verify `keys.xsg` and the channel pointer only: two small requests.
/// Enough to tell whether an update exists (the start-up check); the
/// multi-MB manifest is fetched only when installing. On success the
/// accepted key set / pointer `seq` are recorded in `trust`.
pub fn fetch_pointer_with(
    f: &Fetch<'_>,
    bases: &[String],
    channel: &str,
    product: Product,
    platform: Platform,
    roots: &TrustedKeys,
    trust: &mut TrustState,
) -> Result<PointerCheck> {
    let mut next = trust.clone();
    let small = Tiers::build(bases, std::iter::empty(), &f.backup_bases);
    let newest_keys = |bytes: &[u8]| {
        let keyset = open(bytes, KEYSET_TYPE, roots).and_then(|p| decode_keyset(&p)).ok()?;
        trust.clone().accept_keyset(&keyset, sha256(bytes)).ok()?;
        Some(keyset.version)
    };
    let (keyset_bytes, keyset_base) = fetch_first(
        f,
        &small,
        &format!("v1/keys.xsg{}", nonce_query()),
        MAX_SMALL_FILE,
        None,
        Some(&newest_keys),
    )?;
    let keyset = match open(&keyset_bytes, KEYSET_TYPE, roots).and_then(|p| decode_keyset(&p)) {
        Ok(k) => k,
        Err(e) => {
            let kind = if signed_by_no_root(&keyset_bytes, roots) {
                Kind::RootMismatch
            } else {
                Kind::Signature
            };
            crate::logfile::write(&format!("verify keys.xsg: FAILED ({}): {e:#}", kind.as_str()));
            return Err(e).context("keys.xsg").kind(kind);
        }
    };
    crate::logfile::write(&format!("verify keys.xsg: ok, keyset version {}", keyset.version));
    next.accept_keyset(&keyset, sha256(&keyset_bytes))
        .map_err(|e| stale_backup(&small, &keyset_base, "keys.xsg", e))
        .kind(Kind::Signature)?;
    let release_keys = keyset.trusted().kind(Kind::Signature)?;

    let newest_pointer = |bytes: &[u8]| {
        let pointer = open(bytes, CHANNEL_TYPE, &release_keys).and_then(|p| decode_channel(&p)).ok()?;
        next.clone().accept_channel(&pointer, sha256(bytes)).ok()?;
        (pointer.channel == channel).then_some(pointer.seq)
    };
    let (pointer_bytes, pointer_base) = fetch_first(
        f,
        &small,
        &format!("v1/channels/{channel}.xsg{}", nonce_query()),
        MAX_SMALL_FILE,
        None,
        Some(&newest_pointer),
    )?;
    let pointer = open(&pointer_bytes, CHANNEL_TYPE, &release_keys)
        .and_then(|p| decode_channel(&p))
        .with_context(|| format!("channel {channel}"))
        .kind(Kind::Signature)?;
    crate::logfile::write(&format!(
        "verify channel {channel}: ok, seq {} ({} entries)",
        pointer.seq,
        pointer.entries.len()
    ));
    if pointer.channel != channel {
        return Err(fail(
            Kind::Signature,
            format!("requested channel {channel:?}, got {:?}", pointer.channel),
        ));
    }
    next.accept_channel(&pointer, sha256(&pointer_bytes))
        .map_err(|e| stale_backup(&small, &pointer_base, "channel pointer", e))
        .kind(Kind::Signature)?;
    let entry = pointer
        .entries
        .iter()
        .find(|e| e.product == product && e.platform == platform)
        .cloned()
        .ok_or_else(|| {
            fail(
                Kind::NotInstalled,
                format!(
                    "channel {channel} has no {} build for {}",
                    product.as_str(),
                    platform.as_str()
                ),
            )
        })?;

    let configured: &[String] = if f.health.choice().is_some() && !pointer.backup_base_urls.is_empty() {
        &[] // the signed list alone, in its order
    } else {
        &small.backup
    };
    let tiers = Tiers::build(
        &small.primary,
        &pointer.base_urls,
        configured.iter().chain(&pointer.backup_base_urls),
    );
    let expired = pointer.expires_unix != 0 && pointer.expires_unix < crate::now_unix();
    *trust = next;
    Ok(PointerCheck {
        keyset,
        pointer,
        entry,
        mirrors: tiers.primary,
        backup_mirrors: tiers.backup,
        expired,
        release_keys,
    })
}

/// [`fetch_release`] with retries, progress and the local manifest cache.
pub fn fetch_release_with(
    f: &Fetch<'_>,
    bases: &[String],
    channel: &str,
    product: Product,
    platform: Platform,
    roots: &TrustedKeys,
    trust: &mut TrustState,
) -> Result<Release> {
    // Trust is committed only once the manifest verified too.
    let mut next = trust.clone();
    let PointerCheck { keyset, pointer, entry, mirrors, backup_mirrors, expired, release_keys } =
        fetch_pointer_with(f, bases, channel, product, platform, roots, &mut next)?;
    let local = f
        .local_manifests
        .as_deref()
        .and_then(|dir| local_manifest(dir, &entry));
    let manifest_bytes = match local {
        Some(bytes) => {
            crate::logfile::write(&format!(
                "manifest {}: using the local copy ({} bytes)",
                hex_hash(&entry.manifest_sha256),
                bytes.len()
            ));
            bytes
        }
        None => {
            let rel = manifest_rel_path(&entry.manifest_sha256);
            let tiers = Tiers { primary: mirrors.clone(), backup: backup_mirrors.clone() };
            match (&f.local_manifests, &f.manifest_download) {
                (Some(dir), Some(opts)) => download_manifest(f, &tiers, &dir.join(".download"), &rel, &entry, opts)?,
                _ => {
                    let expect = Some((&entry.manifest_sha256, entry.manifest_length));
                    fetch_first(f, &tiers, &rel, entry.manifest_length, expect, None)?.0
                }
            }
        }
    };
    let manifest_sha256 = sha256(&manifest_bytes);
    if manifest_sha256 != entry.manifest_sha256 || manifest_bytes.len() as u64 != entry.manifest_length
    {
        return Err(fail(
            Kind::Integrity,
            format!("manifest {} digest/length mismatch", hex_hash(&entry.manifest_sha256)),
        ));
    }
    let manifest = open(&manifest_bytes, MANIFEST_TYPE, &release_keys)
        .and_then(|p| decode_manifest(&p))
        .context("manifest")
        .kind(Kind::Signature)?;
    if (manifest.product, manifest.platform, manifest.build_seq, manifest.version.as_str())
        != (entry.product, entry.platform, entry.build_seq, entry.version.as_str())
    {
        return Err(fail(Kind::Signature, "manifest does not match its channel entry"));
    }
    crate::logfile::write(&format!(
        "verify manifest {}: ok, {} {} build {} ({} entries, {} blobs)",
        hex_hash(&manifest_sha256),
        manifest.product.as_str(),
        manifest.platform.as_str(),
        manifest.build_seq,
        manifest.entries.len(),
        manifest.blobs.len()
    ));
    *trust = next;
    Ok(Release {
        keyset,
        pointer,
        entry,
        manifest,
        manifest_bytes,
        manifest_sha256,
        mirrors,
        backup_mirrors,
        expired,
    })
}
