//! Concurrent blob downloader (design §4.4).
//!
//! * Resume at blob granularity: finished `<sha>.xblob` files in the cache
//!   are re-hashed and kept (also across launcher restarts).
//! * Each blob streams to `<sha>.part` while hashing; it is renamed to
//!   `<sha>.xblob` only if length and SHA-256 match the signed manifest.
//!   A `.part` left by a failed attempt (or an earlier run) is resumed with
//!   `Range` where the mirror honours it; Cloudflare Pages does not (200 +
//!   whole file), so there the blob restarts from 0. A `.part` that fails
//!   the final hash is deleted.
//! * Retry with exponential backoff + jitter per mirror, then the next
//!   mirror. Mirror tiers ([`crate::mirrors`]): every blob tries the
//!   primaries first; a backup only after that blob failed on them. A
//!   primary that failed at the host level cools down
//!   ([`DownloadOptions::mirror_cooldown`]): other blobs skip it meanwhile,
//!   then one blob probes it again. Mirrors skipped this way are still
//!   tried last before a blob fails.
//!   Each retry is counted in `Progress::retries` (UI: 网络较慢，正在重试).
//!   An attempt that broke off after delivering a useful part of the body
//!   ([`productive_bytes`]) does not use up the per-mirror budget (Pages
//!   restarts every broken transfer at 0, so on a lossy link most attempts
//!   end that way); the total per mirror is still capped
//!   ([`MAX_ATTEMPTS_FACTOR`]).
//! * A blob that failed every mirror is put back at the end of the queue
//!   and tried again in a later round ([`ROUNDS`]) while the other blobs
//!   go on; only then does the update fail.
//! * Local file errors (`.part` write / rename) never cool a mirror down
//!   and keep the `.part`; Windows sharing violations (anti-virus, the
//!   search indexer) are retried ([`crate::fsutil::retry_transient`]).
//! * Optional global rate limit; cancellation through `Progress::cancel`.
//! * Seeds (offline payloads, [`crate::offline`]): before anything is
//!   fetched, a missing blob found under a seed directory (site layout) is
//!   cloned / hard-linked / copied into the cache and re-hashed; it is used
//!   only if its stored length and SHA-256 match the signed manifest.
//!   Anything else is fetched from the mirrors as usual.

mod chosen;
mod look_round;

use std::collections::VecDeque;
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::Result;
use sha2::{Digest, Sha256};
use xlqy_dist_core::filepack::FilePack;
use xlqy_dist_core::model::BlobRef;
use xlqy_dist_core::store::blob_rel_path;
use xlqy_dist_core::{hex_hash, Hash};

use crate::error::{fail, kind_of, Kind};
use crate::fsutil::{rename_retry, retry_transient, reuse_file};
use crate::mirrors::{Health, Tiers};
use crate::progress::{Phase, Progress};
use crate::transport::{join_url, Transport};

/// Rounds over the queue: a blob that failed all mirrors is retried this
/// many times in total before the download fails.
pub const ROUNDS: u32 = 3;
/// Cap on attempts per mirror (productive ones included), as a multiple of
/// [`DownloadOptions::attempts_per_mirror`].
pub const MAX_ATTEMPTS_FACTOR: u32 = 4;

/// Body bytes an attempt must have delivered to count as productive: a
/// quarter of the file, at most 1 MiB.
pub fn productive_bytes(len: u64) -> u64 {
    (len / 4).clamp(1, 1 << 20)
}

#[derive(Clone, Debug)]
pub struct DownloadOptions {
    pub concurrency: usize,
    pub attempts_per_mirror: u32,
    pub backoff_base: Duration,
    pub backoff_max: Duration,
    /// Bytes per second across all workers; `None` = unlimited.
    pub limit_rate: Option<u64>,
    /// Local site-layout directories tried before the mirrors (offline
    /// payloads). Their bytes are verified like downloaded ones.
    pub seeds: Vec<PathBuf>,
    /// Files the player chose (从文件安装), used before the seeds.
    pub packs: Vec<FilePack>,
    /// How long other blobs skip a mirror after a host-level failure
    /// ([`crate::mirrors::COOLDOWN`]).
    pub mirror_cooldown: Duration,
    /// How the player's region is learned (China: an unstable primary is
    /// left at once; elsewhere it is retried). [`crate::region`].
    pub region: crate::region::RegionPolicy,
    /// When the primaries count as too slow ([`crate::mirrors::SlowPolicy`]).
    pub slow: crate::mirrors::SlowPolicy,
    /// Files in flight on each backup mirror at once
    /// ([`BACKUP_CONCURRENCY`]). A backup (≈ 1 Mbit/s for everybody on the
    /// ECS mirror) is saturated by one or two connections; while a primary
    /// cools down the other workers wait for it instead of moving more
    /// files to a slow backup. A node measured below a quarter of the
    /// fastest node's throughput gets one slot.
    pub backup_concurrency: usize,
    /// Mirror health shared with the rest of the operation (the signed
    /// chain fetch); `None`: a fresh one with `mirror_cooldown`.
    pub health: Option<Health>,
    /// Choose the host by its speed ([`crate::choice`]); `None`: the tiers.
    pub choose: Option<crate::choice::ChoicePolicy>,
}

/// Default [`DownloadOptions::backup_concurrency`].
pub const BACKUP_CONCURRENCY: usize = 2;

impl Default for DownloadOptions {
    fn default() -> Self {
        Self {
            concurrency: 6,
            attempts_per_mirror: 8,
            backoff_base: Duration::from_secs(1),
            backoff_max: Duration::from_secs(60),
            limit_rate: None,
            seeds: Vec::new(),
            packs: Vec::new(),
            mirror_cooldown: crate::mirrors::COOLDOWN,
            region: crate::region::RegionPolicy::Detect,
            slow: crate::mirrors::SlowPolicy::default(),
            backup_concurrency: BACKUP_CONCURRENCY,
            health: None,
            choose: None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DownloadStats {
    pub needed: usize,
    pub from_cache: usize,
    pub fetched: Vec<Hash>,
    pub bytes_fetched: u64,
    /// Blobs taken from a seed directory (verified).
    pub seeded: usize,
    pub seeded_bytes: u64,
    /// Seed files that existed but did not match the manifest (fetched instead).
    pub seed_rejected: usize,
}

pub fn cached_path(cache: &Path, sha: &Hash) -> PathBuf {
    cache.join(format!("{}.xblob", hex_hash(sha)))
}

/// Hash a cached blob; true if it is exactly the expected stored bytes.
pub fn cache_hit(cache: &Path, blob: &BlobRef) -> bool {
    let path = cached_path(cache, &blob.sha256);
    let Ok(meta) = fs::metadata(&path) else {
        return false;
    };
    if meta.len() != blob.stored_length {
        return false;
    }
    let Ok(mut file) = fs::File::open(&path) else {
        return false;
    };
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => hasher.update(&buf[..n]),
            Err(_) => return false,
        }
    }
    let digest: Hash = hasher.finalize().into();
    digest == blob.sha256
}

/// One file to fetch: its digest/length, site path and retry round.
struct Item {
    blob: BlobRef,
    rel: String,
    round: u32,
    not_before: Option<Instant>,
}

struct Shared<'a> {
    transport: &'a dyn Transport,
    cache: &'a Path,
    opts: &'a DownloadOptions,
    progress: &'a Progress,
    queue: Mutex<VecDeque<Item>>,
    tiers: Tiers,
    health: Health,
    /// The backup mirrors (nodes): slots in use and measured throughput.
    nodes: Vec<Node>,
    chosen: Option<chosen::Chosen>,
    error: Mutex<Option<anyhow::Error>>,
    fetched: Mutex<Vec<Hash>>,
    bytes: AtomicU64,
    /// Bytes streamed this run (rate limiting), including failed attempts.
    streamed: AtomicU64,
    started: Instant,
    log: &'a (dyn Fn(&str) + Sync),
}

/// Ensure every blob in `blobs` is present and verified in `cache`
/// (primary mirrors only; see [`download_blobs_tiered`]).
pub fn download_blobs(
    transport: &dyn Transport,
    mirrors: &[String],
    cache: &Path,
    blobs: &[BlobRef],
    opts: &DownloadOptions,
    progress: &Progress,
    log: &(dyn Fn(&str) + Sync),
) -> Result<DownloadStats> {
    let tiers = Tiers { primary: mirrors.to_vec(), backup: Vec::new() };
    download_blobs_tiered(transport, &tiers, cache, blobs, opts, progress, log)
}

/// [`download_blobs`] with backup mirrors: `tiers.backup` serves a blob
/// only after it failed on `tiers.primary` (or while they cool down).
pub fn download_blobs_tiered(
    transport: &dyn Transport,
    tiers: &Tiers,
    cache: &Path,
    blobs: &[BlobRef],
    opts: &DownloadOptions,
    progress: &Progress,
    log: &(dyn Fn(&str) + Sync),
) -> Result<DownloadStats> {
    fs::create_dir_all(cache)?;
    let mut missing = VecDeque::new();
    let mut stats = DownloadStats {
        needed: blobs.len(),
        ..Default::default()
    };
    let total: u64 = blobs.iter().map(|b| b.stored_length).sum();
    progress.reset(total, blobs.len() as u64);
    for blob in blobs {
        if cache_hit(cache, blob) {
            stats.from_cache += 1;
            progress.add_bytes(blob.stored_length);
            progress.blobs_done.fetch_add(1, Ordering::Relaxed);
        } else {
            let _ = fs::remove_file(cached_path(cache, &blob.sha256));
            missing.push_back(blob.clone());
        }
    }
    if !opts.packs.is_empty() && !missing.is_empty() {
        let phase = progress.phase();
        progress.set_phase(Phase::Seeding);
        missing = crate::filepacks::fill_cache(cache, &opts.packs, missing, progress, log, &mut stats)?;
        progress.set_phase(phase);
    }
    if !opts.seeds.is_empty() && !missing.is_empty() {
        let phase = progress.phase();
        progress.set_phase(Phase::Seeding);
        missing = seed_blobs(cache, &opts.seeds, missing, progress, log, &mut stats);
        progress.set_phase(phase);
    }
    // `.part` files of blobs still missing are resumed; others are dropped.
    if let Ok(entries) = fs::read_dir(cache) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "part") {
                let wanted = missing.iter().any(|b| {
                    path.file_stem().is_some_and(|s| s.to_string_lossy() == hex_hash(&b.sha256))
                });
                if !wanted {
                    let _ = fs::remove_file(&path);
                }
            }
        }
    }
    if missing.is_empty() {
        return Ok(stats);
    }
    let items = missing
        .into_iter()
        .map(|blob| Item { rel: blob_rel_path(&blob.sha256), blob, round: 0, not_before: None })
        .collect();
    let (fetched, bytes) = fetch_all(transport, tiers, cache, items, opts, progress, log)?;
    stats.fetched = fetched;
    stats.bytes_fetched = bytes;
    Ok(stats)
}

/// Fetch one content-addressed file at `rel` (e.g. a signed manifest) into
/// `dir/<sha>.xblob` with the blob downloader's retries, mirror tiers and
/// `.part` resume. Returns the verified file's path.
#[allow(clippy::too_many_arguments)]
pub fn download_file(
    transport: &dyn Transport,
    tiers: &Tiers,
    dir: &Path,
    rel: &str,
    sha256: &Hash,
    len: u64,
    opts: &DownloadOptions,
    progress: &Progress,
    log: &(dyn Fn(&str) + Sync),
) -> Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let blob = BlobRef { sha256: *sha256, stored_length: len, decoded_length: len, decoded_sha256: *sha256 };
    progress.reset(len, 1);
    let path = cached_path(dir, sha256);
    if cache_hit(dir, &blob) {
        progress.add_bytes(len);
        return Ok(path);
    }
    let _ = fs::remove_file(&path);
    let item = Item { blob, rel: rel.to_string(), round: 0, not_before: None };
    fetch_all(transport, tiers, dir, VecDeque::from([item]), opts, progress, log)?;
    Ok(path)
}

/// Run the workers over `items`; returns (fetched digests, bytes fetched).
fn fetch_all(
    transport: &dyn Transport,
    tiers: &Tiers,
    cache: &Path,
    items: VecDeque<Item>,
    opts: &DownloadOptions,
    progress: &Progress,
    log: &(dyn Fn(&str) + Sync),
) -> Result<(Vec<Hash>, u64)> {
    if tiers.primary.is_empty() && tiers.backup.is_empty() {
        return Err(fail(Kind::Config, "no download mirror configured"));
    }
    let health = opts.health.clone().unwrap_or_else(|| {
        let h = Health::new(opts.mirror_cooldown).with_slow_policy(opts.slow).with_choice(opts.choose);
        if !tiers.backup.is_empty() && opts.choose.is_none() {
            h.region.detect(opts.region, tiers.primary.first().map(String::as_str), tiers.backup.first().map(String::as_str));
        }
        h
    });
    let chosen = chosen::Chosen::new(&health, tiers, &items);
    let shared = Shared {
        transport,
        cache,
        opts,
        progress,
        queue: Mutex::new(items),
        tiers: tiers.clone(),
        health,
        chosen,
        nodes: tiers.backup.iter().map(|u| Node::new(u)).collect(),
        error: Mutex::new(None),
        fetched: Mutex::new(Vec::new()),
        bytes: AtomicU64::new(0),
        streamed: AtomicU64::new(0),
        started: Instant::now(),
        log,
    };
    let workers = opts.concurrency.clamp(1, 32);
    let done = std::sync::atomic::AtomicBool::new(false);
    if let Some(chosen) = &shared.chosen {
        chosen.start(&shared);
    }
    std::thread::scope(|scope| {
        if let Some(chosen) = &shared.chosen {
            let (shared, done) = (&shared, &done);
            scope.spawn(move || chosen.watch(shared, done));
        } else if !shared.tiers.backup.is_empty() {
            scope.spawn(|| watch_primary_speed(&shared, &done));
        }
        let handles: Vec<_> = (0..workers).map(|_| scope.spawn(|| worker(&shared))).collect();
        for h in handles {
            let _ = h.join();
        }
        done.store(true, Ordering::Release);
    });
    if let Some(err) = shared.error.into_inner().unwrap_or_else(|p| p.into_inner()) {
        return Err(err);
    }
    if progress.cancelled() {
        return Err(fail(Kind::Cancelled, "download cancelled"));
    }
    let fetched = shared.fetched.into_inner().unwrap_or_else(|p| p.into_inner());
    Ok((fetched, shared.bytes.load(Ordering::Relaxed)))
}

/// Fill the cache from seed directories; returns the blobs still missing.
fn seed_blobs(
    cache: &Path,
    seeds: &[PathBuf],
    missing: VecDeque<BlobRef>,
    progress: &Progress,
    log: &(dyn Fn(&str) + Sync),
    stats: &mut DownloadStats,
) -> VecDeque<BlobRef> {
    if let Ok(entries) = fs::read_dir(cache) {
        for entry in entries.flatten() {
            if entry.path().extension().is_some_and(|e| e == "seed") {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
    let queue = Mutex::new(missing.into_iter().collect::<Vec<_>>());
    let left = Mutex::new(VecDeque::new());
    let seeded = AtomicU64::new(0);
    let seeded_bytes = AtomicU64::new(0);
    let rejected = AtomicU64::new(0);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| loop {
                if progress.cancelled() {
                    return;
                }
                let Some(blob) = queue.lock().unwrap().pop() else {
                    return;
                };
                let mut used = false;
                for seed in seeds {
                    match seed_one(cache, seed, &blob) {
                        SeedResult::Used(method) => {
                            log(&format!(
                                "seeded {} {} from {} ({method})",
                                hex_hash(&blob.sha256),
                                blob.stored_length,
                                seed.display()
                            ));
                            seeded.fetch_add(1, Ordering::Relaxed);
                            seeded_bytes.fetch_add(blob.stored_length, Ordering::Relaxed);
                            progress.add_bytes(blob.stored_length);
                            progress.blobs_done.fetch_add(1, Ordering::Relaxed);
                            used = true;
                            break;
                        }
                        SeedResult::Absent => {}
                        SeedResult::Rejected(why) => {
                            log(&format!(
                                "seed rejected {} in {}: {why}",
                                hex_hash(&blob.sha256),
                                seed.display()
                            ));
                            rejected.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                }
                if !used {
                    left.lock().unwrap().push_back(blob);
                }
            });
        }
    });
    let mut left = left.into_inner().unwrap();
    // A cancelled run leaves the rest for the mirrors (which see the cancel).
    left.extend(queue.into_inner().unwrap());
    stats.seeded += seeded.into_inner() as usize;
    stats.seeded_bytes += seeded_bytes.into_inner();
    stats.seed_rejected = rejected.into_inner() as usize;
    left
}

enum SeedResult {
    Used(&'static str),
    Absent,
    Rejected(String),
}

/// Put `<seed>/v1/blobs/../<sha>.xblob` into the cache if it is exactly the
/// signed stored bytes. The copy goes through `<sha>.seed` (never `.part`:
/// a hard-linked file must never be appended to by a resumed download).
fn seed_one(cache: &Path, seed: &Path, blob: &BlobRef) -> SeedResult {
    let src = crate::offline::seed_blob_path(seed, &blob.sha256);
    let Ok(meta) = fs::metadata(&src) else {
        return SeedResult::Absent;
    };
    if !meta.is_file() || meta.len() != blob.stored_length {
        return SeedResult::Rejected(format!("{} bytes, expected {}", meta.len(), blob.stored_length));
    }
    let tmp = cache.join(format!("{}.seed", hex_hash(&blob.sha256)));
    let _ = fs::remove_file(&tmp);
    let method = match reuse_file(&src, &tmp, true) {
        Ok(m) => m,
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            return SeedResult::Rejected(format!("copy: {e:#}"));
        }
    };
    let good = hash_file(&tmp) == Some((blob.stored_length, blob.sha256));
    if good && rename_retry(&tmp, &cached_path(cache, &blob.sha256)).is_ok() {
        SeedResult::Used(match method {
            crate::fsutil::ReuseMethod::Clone => "clone",
            crate::fsutil::ReuseMethod::HardLink => "hardlink",
            crate::fsutil::ReuseMethod::Copy => "copy",
        })
    } else {
        let _ = fs::remove_file(&tmp);
        SeedResult::Rejected("sha256 mismatch".into())
    }
}

/// (length, SHA-256) of a file; `None` if unreadable.
fn hash_file(path: &Path) -> Option<(u64, Hash)> {
    let (hasher, len) = hash_part(path)?;
    Some((len, hasher.finalize().into()))
}

fn worker(s: &Shared<'_>) {
    loop {
        if s.progress.cancelled() || s.error.lock().map(|e| e.is_some()).unwrap_or(true) {
            return;
        }
        let Some(mut item) = s.queue.lock().ok().and_then(|mut q| q.pop_front()) else {
            return;
        };
        if let Some(due) = item.not_before {
            let wait = due.saturating_duration_since(Instant::now());
            if !crate::remote::sleep_unless_cancelled(wait, Some(s.progress)) {
                return;
            }
        }
        match fetch_with_retry(s, &item) {
            Ok(()) => {
                s.progress.blobs_done.fetch_add(1, Ordering::Relaxed);
                s.fetched.lock().unwrap().push(item.blob.sha256);
                crate::fault::hit("blob-done");
            }
            Err(e) if kind_of(&e) == Kind::Network && item.round + 1 < ROUNDS => {
                // The link may come back: the other blobs go on, this one
                // is tried again after them (and after a pause).
                item.round += 1;
                (s.log)(&format!(
                    "blob {}: round {} of {ROUNDS} failed, retrying later: {e:#}",
                    hex_hash(&item.blob.sha256),
                    item.round
                ));
                s.progress.note_retry(&format!("blob {}", hex_hash(&item.blob.sha256)));
                item.not_before = Some(Instant::now() + s.opts.backoff_max);
                s.queue.lock().unwrap().push_back(item);
            }
            Err(e) => {
                let mut slot = s.error.lock().unwrap();
                if slot.is_none() {
                    *slot = Some(e);
                }
                return;
            }
        }
    }
}

/// Download policy (owner, 2026-11-25). Cloudflare (the primaries) is the
/// default source of every file; the backup mirrors take over when
///
/// 1. the primaries are **slow**: their sustained goodput stays below
///    [`crate::mirrors::SlowPolicy::min_bytes_per_s`] (≈ what a backup
///    delivers) for [`crate::mirrors::SlowPolicy::window`]
///    ([`watch_primary_speed`]); the remaining work moves to the backups
///    and one file probes the primary every `reprobe`, moving everything
///    back when it is fast again; or
/// 2. the player is **in China and the primary is unstable** (timeout,
///    reset, stall): the file moves on after its first such failure and
///    the primary cools down ([`crate::mirrors::Health`]), then one file
///    probes it again.
///
/// Elsewhere an unstable primary is retried with the full ladder; the
/// backups are only the last resort for a file that failed it.
///
/// All backup nodes (the ECS mirror, the Tokyo mirror, ...) work at the
/// same time: each file that goes to the backup tier is pulled by the
/// fastest node with a free slot ([`pick_backup`]), so a faster node
/// takes more of the queue; a node that fails a file cools down and the
/// file goes to the next node. Partial bodies are kept across every switch
/// and resumed with Range where the mirror has it; every file is verified
/// against its signed SHA-256 before use, whatever mix of sources wrote it.
///
/// With [`DownloadOptions::choose`] none of this applies: [`chosen`].
fn fetch_with_retry(s: &Shared<'_>, item: &Item) -> Result<()> {
    if let Some(chosen) = &s.chosen {
        return chosen.fetch(s, item);
    }
    loop {
        match fetch_round(s, item) {
            Err(e) if crate::mirrors::reclaimed(&e) => {
                (s.log)(&format!("blob {}: back to the primary: {e:#}", hex_hash(&item.blob.sha256)));
                continue;
            }
            other => return other,
        }
    }
}

/// One pass over the tiers for `item` (see [`fetch_with_retry`]).
fn fetch_round(s: &Shared<'_>, item: &Item) -> Result<()> {
    let (rel, blob) = (item.rel.as_str(), &item.blob);
    let mut last = None;
    let mut skipped: Vec<&String> = Vec::new();
    let primaries = s.tiers.primary.len();
    for (i, mirror) in s.tiers.primary.iter().enumerate() {
        let only = i + 1 == primaries && s.nodes.is_empty();
        let Some(how) = primary_use(s, mirror, only) else {
            skipped.push(mirror);
            continue;
        };
        match try_mirror(s, mirror, rel, blob, how) {
            Ok(()) => return Ok(()),
            Err(e) if is_fatal(&e) => return Err(e),
            Err(e) => last = Some(e),
        }
    }
    let mut tried: Vec<usize> = Vec::new();
    loop {
        let result = match pick_backup(s, &tried, &skipped) {
            Pick::Node(i, _slot) => {
                let node = &s.nodes[i];
                (s.log)(&format!(
                    "blob {}: trying backup mirror {} ({})",
                    hex_hash(&blob.sha256),
                    node.url,
                    node.describe()
                ));
                tried.push(i);
                // A file that reached the backups because the primary was
                // switched off (slow, or cooling in China) goes back to it
                // once it is usable; one that failed the primary's whole
                // ladder (abroad) stays.
                let how = if !skipped.is_empty() || s.health.skip_cooling_primaries() { Use::Reclaimable } else { Use::Normal };
                try_mirror(s, &node.url, rel, blob, how)
            }
            Pick::Primary(p, how) => {
                // The primary is usable again while this file waited.
                skipped.retain(|m| *m != p);
                try_mirror(s, p, rel, blob, how)
            }
            Pick::Exhausted => break,
            Pick::Cancelled => return Err(fail(Kind::Cancelled, "download cancelled")),
        };
        match result {
            Ok(()) => return Ok(()),
            Err(e) if is_fatal(&e) || crate::mirrors::reclaimed(&e) => return Err(e),
            Err(e) => last = Some(e),
        }
    }
    // Everything else failed: the mirrors skipped above are the last chance.
    for mirror in skipped {
        match try_mirror(s, mirror, rel, blob, Use::Normal) {
            Ok(()) => return Ok(()),
            Err(e) if is_fatal(&e) => return Err(e),
            Err(e) => last = Some(e),
        }
    }
    let err = last.unwrap_or_else(|| fail(Kind::Network, "no mirror"));
    let kind = kind_of(&err);
    Err(fail(
        kind,
        format!("blob {}: all mirrors failed: {err:#}", hex_hash(&blob.sha256)),
    ))
}

/// How a primary is used for one file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Use {
    Normal,
    /// The one file that measures a demoted (slow) primary.
    SlowProbe,
    /// A backup transfer that returns to the primary when it is usable
    /// again and this file would still take long ([`SlowPolicy::reclaim_after`]).
    ///
    /// [`SlowPolicy::reclaim_after`]: crate::mirrors::SlowPolicy::reclaim_after
    Reclaimable,
}

/// May this file use `mirror` (a primary) now? `None`: skip it (it is
/// switched off as slow, or cools down after instability in China).
fn primary_use(s: &Shared<'_>, mirror: &str, only: bool) -> Option<Use> {
    if only {
        return Some(Use::Normal);
    }
    if s.health.demoted() {
        if s.health.admit_slow_probe() {
            (s.log)(&format!("probing {mirror} (switched off as slow)"));
            return Some(Use::SlowProbe);
        }
        return None;
    }
    if s.health.skip_cooling_primaries() && !s.health.admit(mirror) {
        return None;
    }
    Some(Use::Normal)
}

/// One backup mirror of this download.
struct Node {
    url: String,
    busy: AtomicUsize,
    /// Body bytes received and microseconds spent in attempts (all of them,
    /// failed ones included): the node's measured throughput.
    bytes: AtomicU64,
    micros: AtomicU64,
}

impl Node {
    fn new(url: &str) -> Self {
        Self { url: url.to_string(), busy: AtomicUsize::new(0), bytes: AtomicU64::new(0), micros: AtomicU64::new(0) }
    }

    /// Bytes per second; `None` until it has served for a moment.
    fn rate(&self) -> Option<f64> {
        let us = self.micros.load(Ordering::Relaxed);
        (us >= 200_000).then(|| self.bytes.load(Ordering::Relaxed) as f64 * 1e6 / us as f64)
    }

    fn record(&self, bytes: u64, spent: Duration) {
        self.bytes.fetch_add(bytes, Ordering::Relaxed);
        self.micros.fetch_add(spent.as_micros() as u64, Ordering::Relaxed);
    }

    fn describe(&self) -> String {
        match self.rate() {
            Some(r) => format!("{:.0} KB/s measured, {} in flight", r / 1000.0, self.busy.load(Ordering::Relaxed)),
            None => format!("not measured yet, {} in flight", self.busy.load(Ordering::Relaxed)),
        }
    }
}

/// Outcome of waiting for the backup tier.
enum Pick<'s, 'm> {
    /// Backup node `i` and its slot (released on drop).
    Node(usize, SlotGuard<'s>),
    /// One of the primaries this file skipped is usable again.
    Primary(&'m String, Use),
    /// Every backup node was tried for this file.
    Exhausted,
    Cancelled,
}

struct SlotGuard<'s>(&'s AtomicUsize);

impl Drop for SlotGuard<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// The backup node that pulls this file: among the nodes not yet tried for
/// it (healthy ones first; cooling ones only when no healthy one is left),
/// the fastest measured one with a free slot (unmeasured nodes count as
/// fastest, so every node gets measured). Waits while all are busy, unless
/// a primary in `skipped` (skipped, not failed for this file) becomes
/// usable again first.
fn pick_backup<'s, 'm>(s: &'s Shared<'_>, tried: &[usize], skipped: &[&'m String]) -> Pick<'s, 'm> {
    let cap = s.opts.backup_concurrency.max(1);
    let mut logged = false;
    loop {
        let untried: Vec<usize> = (0..s.nodes.len()).filter(|i| !tried.contains(i)).collect();
        if untried.is_empty() {
            return Pick::Exhausted;
        }
        let healthy: Vec<usize> = untried.iter().copied().filter(|&i| !s.health.cooling(&s.nodes[i].url)).collect();
        let pool = if healthy.is_empty() { untried } else { healthy };
        let best = s.nodes.iter().filter_map(Node::rate).fold(0.0f64, f64::max);
        let mut order = pool.clone();
        order.sort_by(|&a, &b| {
            let (ra, rb) = (s.nodes[a].rate().unwrap_or(f64::INFINITY), s.nodes[b].rate().unwrap_or(f64::INFINITY));
            rb.partial_cmp(&ra).unwrap_or(std::cmp::Ordering::Equal)
        });
        for i in order {
            let node = &s.nodes[i];
            let slow = node.rate().is_some_and(|r| r < best / 4.0);
            let node_cap = if slow { 1 } else { cap };
            let busy = node.busy.load(Ordering::Acquire);
            if busy < node_cap
                && node.busy.compare_exchange(busy, busy + 1, Ordering::AcqRel, Ordering::Acquire).is_ok()
            {
                return Pick::Node(i, SlotGuard(&node.busy));
            }
        }
        if let Some(p) = skipped.first() {
            let ready = if s.health.demoted() { s.health.slow_probe_due() } else { !s.health.cooling(p) };
            if ready {
                if let Some(how) = primary_use(s, p, false) {
                    return Pick::Primary(p, how);
                }
            }
        }
        if !logged {
            (s.log)("backup mirrors busy: waiting for a free slot");
            logged = true;
        }
        if !crate::remote::sleep_unless_cancelled(Duration::from_millis(50), Some(s.progress)) {
            return Pick::Cancelled;
        }
    }
}

/// Policy rule 1: sample the primaries' goodput while any worker uses them;
/// below the minimum for a whole window, switch the rest to the backup.
fn watch_primary_speed(s: &Shared<'_>, done: &std::sync::atomic::AtomicBool) {
    let tick = Duration::from_millis(100);
    let mut samples: VecDeque<(Instant, u64)> = VecDeque::new();
    while !done.load(Ordering::Acquire) && !s.progress.cancelled() {
        std::thread::sleep(tick);
        let policy = s.health.slow_policy();
        if s.health.demoted() || !s.health.primary_busy_now() {
            samples.clear();
            continue;
        }
        let (now, bytes) = (Instant::now(), s.health.primary_bytes_total());
        samples.push_back((now, bytes));
        while samples.len() > 2 && now - samples[1].0 >= policy.window {
            samples.pop_front();
        }
        let (t0, b0) = samples[0];
        let age = now - t0;
        if age < policy.window {
            continue;
        }
        let rate = ((bytes - b0) as f64 / age.as_secs_f64()) as u64;
        if rate < policy.min_bytes_per_s {
            let reason = format!(
                "{rate} B/s over the last {:.0} s, below {} B/s",
                age.as_secs_f64(),
                policy.min_bytes_per_s
            );
            (s.log)(&format!("primary too slow: {reason}"));
            s.health.demote(&reason);
            samples.clear();
        }
    }
}

fn is_fatal(e: &anyhow::Error) -> bool {
    matches!(kind_of(e), Kind::Cancelled | Kind::DiskFull | Kind::Permission)
}

/// Attempts at one mirror: up to `attempts_per_mirror` unproductive ones
/// (an attempt that delivered [`productive_bytes`] before it broke off does
/// not count), at most `attempts_per_mirror * MAX_ATTEMPTS_FACTOR` in all.
/// Reports the outcome to the mirror health (a host-level failure starts
/// its cooldown).
fn try_mirror(s: &Shared<'_>, mirror: &str, rel: &str, blob: &BlobRef, how: Use) -> Result<()> {
    let url = join_url(mirror, rel);
    // A primary with a backup behind it: measured (rule 1), and in China
    // left after its first network failure (rule 2).
    let fallback = !s.tiers.backup.is_empty() && !s.tiers.is_backup(mirror);
    let _busy = fallback.then(|| s.health.primary_busy());
    let budget = s.opts.attempts_per_mirror.max(1);
    let cap = budget.saturating_mul(MAX_ATTEMPTS_FACTOR);
    let probe_started = Instant::now();
    let probe_bytes = AtomicU64::new(0);
    let ctx = AttemptCtx { primary: fallback, how, probe_started, probe_bytes: &probe_bytes, chosen: None };
    let (mut unproductive, mut integrity, mut attempt) = (0u32, 0u32, 0u32);
    let err = loop {
        if s.progress.cancelled() {
            s.health.release(mirror);
            return Err(fail(Kind::Cancelled, "download cancelled"));
        }
        if fallback && how == Use::Normal && s.health.demoted() {
            s.health.release(mirror);
            return Err(moved_error(&url));
        }
        let mut delivered = 0u64;
        let began = Instant::now();
        let result = fetch_once(s, &url, blob, &mut delivered, &ctx);
        if let Some(node) = s.nodes.iter().find(|n| n.url == mirror) {
            node.record(delivered, began.elapsed());
        }
        attempt += 1;
        match result {
            Ok(n) => {
                if how == Use::SlowProbe {
                    let secs = probe_started.elapsed().as_secs_f64();
                    let rate = (probe_bytes.load(Ordering::Relaxed) as f64 / secs.max(0.001)) as u64;
                    let fast = rate >= s.health.slow_policy().min_bytes_per_s || secs < 1.0;
                    s.health.slow_probe_done(fast, &format!("{n} bytes at {rate} B/s"));
                }
                s.health.succeeded(mirror);
                s.bytes.fetch_add(n, Ordering::Relaxed);
                (s.log)(&format!("fetched {} {n} {url}", hex_hash(&blob.sha256)));
                return Ok(());
            }
            Err(e) => {
                let kind = kind_of(&e);
                if crate::mirrors::moved(&e) || crate::mirrors::reclaimed(&e) {
                    // Switched to the backup mid-transfer: the `.part` is
                    // kept for it; no mirror failure.
                    if how == Use::SlowProbe {
                        s.health.slow_probe_done(false, "too slow");
                    }
                    s.health.release(mirror);
                    (s.log)(&format!("{url}: {e:#} after {delivered} bytes"));
                    return Err(e);
                }
                let productive = kind == Kind::Network && delivered >= productive_bytes(blob.stored_length);
                (s.log)(&format!(
                    "attempt {} failed {url} after {delivered} bytes{}: {e:#}",
                    attempt - 1,
                    if productive { " (making progress)" } else { "" }
                ));
                if is_fatal(&e) {
                    if how == Use::SlowProbe {
                        s.health.slow_probe_done(false, "interrupted");
                    }
                    s.health.release(mirror);
                    return Err(e);
                }
                // A slow-primary probe is one attempt.
                if how == Use::SlowProbe {
                    break e;
                }
                // Rule 2: in China an unstable primary is left at once.
                if fallback && kind == Kind::Network && s.health.leave_unstable_primary() {
                    (s.log)(&format!("download source: backup mirror for this file (in China and {mirror} unstable: {e:#})"));
                    break e;
                }
                if !productive {
                    unproductive += 1;
                }
                // Corrupt bytes are rarely transient: one retry, then move on.
                if kind == Kind::Integrity {
                    integrity += 1;
                }
                if integrity >= 2 || unproductive >= budget || attempt >= cap {
                    break e;
                }
                s.progress.note_retry(&format!("blob {}", hex_hash(&blob.sha256)));
                // A transfer that was moving is resumed (or restarted) at once.
                let wait = backoff(s.opts, if productive { 0 } else { unproductive.saturating_sub(1) });
                if !crate::remote::sleep_unless_cancelled(wait, Some(s.progress)) {
                    s.health.release(mirror);
                    return Err(fail(Kind::Cancelled, "download cancelled"));
                }
            }
        }
    };
    if how == Use::SlowProbe {
        s.health.slow_probe_done(false, &format!("failed: {err:#}"));
    }
    if s.health.failed(mirror, &err) {
        (s.log)(&format!(
            "mirror {mirror} cools down for {} s after: {err:#}",
            s.opts.mirror_cooldown.as_secs()
        ));
    }
    Err(err)
}

fn backoff(opts: &DownloadOptions, attempt: u32) -> Duration {
    crate::remote::backoff_delay(opts.backoff_base, opts.backoff_max, attempt)
}

/// Hash an existing `.part` file; `None` if unreadable.
fn hash_part(part: &Path) -> Option<(Sha256, u64)> {
    let mut file = fs::File::open(part).ok()?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    let mut len = 0u64;
    loop {
        match file.read(&mut buf) {
            Ok(0) => return Some((hasher, len)),
            Ok(n) => {
                hasher.update(&buf[..n]);
                len += n as u64;
            }
            Err(_) => return None,
        }
    }
}

/// The `.part` being written: file, running hash, bytes counted in progress.
struct PartState {
    file: fs::File,
    hasher: Sha256,
    counted: u64,
}

/// A local file error while writing a download: classified by its I/O kind
/// (disk full, permission) and marked [`LocalIo`] so it never counts
/// against the mirror ([`crate::mirrors::host_level`]).
fn local(e: std::io::Error, what: &str, path: &Path) -> anyhow::Error {
    let kind = match e.kind() {
        std::io::ErrorKind::StorageFull => Kind::DiskFull,
        std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem => Kind::Permission,
        _ => Kind::Internal,
    };
    anyhow::Error::new(LocalIo).context(crate::error::Failure {
        kind,
        detail: format!("{what} {}: {e}", path.display()),
    })
}

/// Marker in an error chain: the failure was on this machine, not the mirror.
#[derive(Debug)]
pub struct LocalIo;

impl std::fmt::Display for LocalIo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("local file error")
    }
}

impl std::error::Error for LocalIo {}

/// What an attempt reports to the speed policy.
struct AttemptCtx<'a> {
    /// A primary with a backup behind it (measured, may be moved).
    primary: bool,
    how: Use,
    probe_started: Instant,
    probe_bytes: &'a AtomicU64,
    /// The host of this transfer, and whether it moves along when the choice
    /// changes.
    chosen: Option<(&'a chosen::Chosen, usize, bool)>,
}

fn reclaim_error(url: &str) -> anyhow::Error {
    anyhow::Error::new(crate::mirrors::Reclaimed).context(crate::error::Failure {
        kind: Kind::Network,
        detail: format!("GET {url}: stopped, the primary is usable again"),
    })
}

/// Should this backup transfer go back to the primary? Checked at most
/// every 250 ms: the primary is usable again (not switched off as slow, not
/// cooling) and the rest of this transfer would take longer than
/// `reclaim_after` at the speed it has had so far.
fn reclaim_due(s: &Shared<'_>, ctx: &AttemptCtx<'_>, remaining: u64, got: u64, attempt_start: Instant) -> bool {
    let elapsed = ctx.probe_started.elapsed();
    let checks = ctx.probe_bytes.load(Ordering::Relaxed);
    let tick = (elapsed.as_millis() / 250) as u64;
    if tick <= checks || elapsed < Duration::from_millis(500) {
        return false;
    }
    ctx.probe_bytes.store(tick, Ordering::Relaxed);
    let Some(primary) = s.tiers.primary.first() else {
        return false;
    };
    if s.health.demoted() || s.health.cooling(primary) {
        return false;
    }
    let rate = got as f64 / attempt_start.elapsed().as_secs_f64().max(0.001);
    let left = remaining.saturating_sub(got) as f64 / rate.max(1.0);
    left > s.health.slow_policy().reclaim_after.as_secs_f64()
}

fn moved_error(url: &str) -> anyhow::Error {
    anyhow::Error::new(crate::mirrors::Moved).context(crate::error::Failure {
        kind: Kind::Network,
        detail: format!("GET {url}: moved to another host"),
    })
}

fn fetch_once(s: &Shared<'_>, url: &str, blob: &BlobRef, delivered: &mut u64, ctx: &AttemptCtx<'_>) -> Result<u64> {
    let part = s.cache.join(format!("{}.part", hex_hash(&blob.sha256)));
    // Resume a partial body when there is one shorter than the blob.
    let (hasher, offset) = match hash_part(&part) {
        Some((h, len)) if len > 0 && len < blob.stored_length => (h, len),
        _ => (Sha256::new(), 0),
    };
    // Plain write access, positioned by seeking: an append-only handle
    // cannot be truncated on Windows (`set_len` fails with "access denied"),
    // which turned every restarted resume into a fatal error there. A
    // scanner holding the file briefly is waited out.
    let mut file = retry_transient(|| {
        fs::OpenOptions::new().write(true).create(true).truncate(offset == 0).open(&part)
    })
    .map_err(|e| local(e, "open", &part))?;
    file.seek(SeekFrom::Start(offset)).map_err(|e| local(e, "seek", &part))?;
    // A failed attempt took its bytes out of the progress counter.
    s.progress.add_bytes(offset);
    let state = std::cell::RefCell::new(PartState { file, hasher, counted: offset });
    let uncount = |st: &mut PartState| {
        s.progress.done_bytes.fetch_sub(
            st.counted.min(s.progress.done_bytes.load(Ordering::Relaxed)),
            Ordering::Relaxed,
        );
        st.counted = 0;
    };
    // The server ignored Range (Cloudflare Pages): start the part over.
    let mut restart = || -> Result<()> {
        let mut st = state.borrow_mut();
        st.file.set_len(0).map_err(|e| local(e, "truncate", &part))?;
        st.file.seek(SeekFrom::Start(0)).map_err(|e| local(e, "seek", &part))?;
        st.hasher = Sha256::new();
        uncount(&mut st);
        Ok(())
    };
    let got = std::cell::Cell::new(0u64);
    let attempt_start = Instant::now();
    let mut sink = |chunk: &[u8]| -> Result<()> {
        {
            let mut st = state.borrow_mut();
            st.file.write_all(chunk).map_err(|e| local(e, "write", &part))?;
            st.hasher.update(chunk);
            st.counted += chunk.len() as u64;
        }
        got.set(got.get() + chunk.len() as u64);
        s.progress.add_bytes(chunk.len() as u64);
        throttle(s, chunk.len() as u64);
        if s.progress.cancelled() {
            return Err(fail(Kind::Cancelled, "download cancelled"));
        }
        if let Some((chosen, host, moves)) = ctx.chosen {
            chosen.delivered(host, chunk.len() as u64);
            if moves && chosen.left_behind(host, blob.stored_length.saturating_sub(offset), got.get(), attempt_start) {
                return Err(moved_error(url));
            }
        } else if ctx.primary {
            let n = chunk.len() as u64;
            s.health.primary_bytes(n);
            match ctx.how {
                // The primaries were found too slow meanwhile: stop, keep
                // the `.part`, go on on the backup.
                Use::Normal if s.health.demoted() => return Err(moved_error(url)),
                Use::SlowProbe => {
                    let total = ctx.probe_bytes.fetch_add(n, Ordering::Relaxed) + n;
                    let policy = s.health.slow_policy();
                    let secs = ctx.probe_started.elapsed().as_secs_f64();
                    if secs >= policy.window.as_secs_f64() && (total as f64 / secs) < policy.min_bytes_per_s as f64 {
                        return Err(moved_error(url));
                    }
                }
                Use::Normal | Use::Reclaimable => {}
            }
        } else if ctx.how == Use::Reclaimable && reclaim_due(s, ctx, blob.stored_length.saturating_sub(offset), got.get(), attempt_start) {
            return Err(reclaim_error(url));
        }
        Ok(())
    };
    let others = ctx.chosen.is_some_and(|(chosen, host, _)| chosen.others(&s.health, host));
    let transport = s.transport.impatient().filter(|_| others).unwrap_or(s.transport);
    let result = transport.fetch_from(url, offset, blob.stored_length, &mut restart, &mut sink);
    *delivered = got.get();
    let st = state.into_inner();
    let checked = result.and_then(|(start, n)| {
        let digest: Hash = st.hasher.clone().finalize().into();
        if start + n != blob.stored_length || digest != blob.sha256 {
            return Err(fail(
                Kind::Integrity,
                format!("blob {}: stored length/sha256 mismatch from {url}", hex_hash(&blob.sha256)),
            ));
        }
        st.file.sync_all().map_err(|e| local(e, "sync", &part))?;
        Ok(n)
    });
    let counted = st.counted;
    drop(st); // close before rename / remove (Windows)
    let finish = checked.and_then(|n| {
        let done = cached_path(s.cache, &blob.sha256);
        rename_retry(&part, &done).map_err(|e| local(e, "rename", &part))?;
        Ok(n)
    });
    if let Err(e) = &finish {
        s.progress.done_bytes.fetch_sub(
            counted.min(s.progress.done_bytes.load(Ordering::Relaxed)),
            Ordering::Relaxed,
        );
        // A transfer that broke off (or a local file error) keeps its bytes
        // for the next attempt; bytes that hash wrong are never reused.
        let keep = matches!(kind_of(e), Kind::Network | Kind::Cancelled) || is_local(e);
        if !keep {
            let _ = fs::remove_file(&part);
        }
    }
    finish
}

/// True when `e` is a local file error ([`LocalIo`]).
pub fn is_local(e: &anyhow::Error) -> bool {
    e.chain().any(|c| c.downcast_ref::<LocalIo>().is_some())
}

fn throttle(s: &Shared<'_>, n: u64) {
    let streamed = s.streamed.fetch_add(n, Ordering::Relaxed) + n;
    let Some(rate) = s.opts.limit_rate.filter(|r| *r > 0) else {
        return;
    };
    let due = Duration::from_secs_f64(streamed as f64 / rate as f64);
    let elapsed = s.started.elapsed();
    if due > elapsed {
        std::thread::sleep((due - elapsed).min(Duration::from_secs(1)));
    }
}
