//! Download source policy (owner, 2026-11-25; `download::fetch_with_retry`):
//! Cloudflare (primary) is the default for every file. The backup mirror
//! (Range-capable, ≈ 1 Mbit/s) takes over when
//! 1. Cloudflare is slow: sustained goodput below what the backup delivers
//!    for a window -> the remaining work moves; Cloudflare is re-probed and
//!    used again when it recovers;
//! 2. the player is in China and Cloudflare is unstable (TLS handshake
//!    hangs, resets, stalls) -> at once, per file, with periodic re-probes.
//!
//! Abroad, an unstable but fast Cloudflare is retried and the backup is
//! never used. Partial files are kept and resumed with Range across a
//! switch. Real HTTP through the default transport against in-process
//! servers (`common::slow_http`), production retry ladders, short limits.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use common::slow_http::{Behaviour, HangServer, SlowServer};
use common::{config, noise, Publisher, GAME};
use xlqy_dist_core::model::{Manifest, PackParams, Product};
use xlqy_dist_core::store::blob_rel_path;
use xlqy_launcher_core::download::DownloadOptions;
use xlqy_launcher_core::mirrors::SlowPolicy;
use xlqy_launcher_core::region::{Region, RegionPolicy};
use xlqy_launcher_core::ops;
use xlqy_launcher_core::paths::{InstallPaths, LAUNCHER_APP, LAUNCHER_EXE_REL};
use xlqy_launcher_core::progress::Progress;
use xlqy_launcher_core::remote::RetryPolicy;
use xlqy_launcher_core::selfupdate::{self, launcher_config};
use xlqy_launcher_core::transport::DefaultTransport;

/// Nothing listens here: connections are refused at once.
const REFUSED: &str = "http://127.0.0.1:1/";

/// In China a file leaves an unstable primary after its first failure.
const PRIMARY_TRIES: usize = 1;

/// Short limits so a test sees many timeouts quickly.
fn transport() -> DefaultTransport {
    DefaultTransport::with_timeouts(
        Duration::from_millis(300),
        Duration::from_millis(600),
        Duration::from_millis(400),
    )
}

fn game_tree(root: &Path, files: u64, variant: u64) {
    fs::create_dir_all(root.join("app/bin")).unwrap();
    fs::create_dir_all(root.join("content/assets")).unwrap();
    fs::write(root.join(GAME), "#!/bin/sh\nexit 0\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(root.join(GAME), fs::Permissions::from_mode(0o755)).unwrap();
    }
    for i in 0..files {
        let seed = if i < 2 { 40 + i + variant * 1000 } else { 40 + i };
        fs::write(root.join(format!("content/assets/p{i:02}.bin")), noise(300_000, seed)).unwrap();
    }
}

struct Fixture {
    dir: tempfile::TempDir,
    publisher: Publisher,
    manifest: Manifest,
    files: u64,
}

impl Fixture {
    fn new(files: u64) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut publisher = Publisher::new(dir.path());
        publisher.params = PackParams { blob_target_decoded: 256 * 1024, ..PackParams::default() };
        game_tree(&dir.path().join("tree"), files, 1);
        let manifest = publisher.publish(&dir.path().join("tree"), 1, &[]);
        publisher.assemble(&dir.path().join("site"));
        assert!(manifest.blobs.len() as u64 >= files, "want about one blob per file");
        Self { dir, publisher, manifest, files }
    }

    /// Publish build `seq` with two changed files (a 20 -> 21 style update).
    fn publish_update(&mut self, seq: u64) -> Manifest {
        let tree = self.dir.path().join("tree");
        game_tree(&tree, self.files, seq);
        self.publisher.manifests.clear(); // custom pack params: full build
        let m = self.publisher.publish(&tree, seq, &[]);
        let site = self.site();
        fs::remove_dir_all(&site).unwrap();
        self.publisher.assemble(&site);
        m
    }

    fn site(&self) -> std::path::PathBuf {
        self.dir.path().join("site")
    }

    fn serve(&self, b: Behaviour) -> SlowServer {
        SlowServer::start(&self.site(), b)
    }

    /// The production retry ladders (attempt counts), short pauses.
    fn config(&self, primary: &str, backup: &str, region: Region) -> ops::Config {
        let mut cfg = config(&self.dir.path().join("game"), vec![primary.into()], self.publisher.roots());
        cfg.backup_urls = vec![backup.into()];
        cfg.download = DownloadOptions {
            concurrency: 3,
            backoff_base: Duration::from_millis(1),
            backoff_max: Duration::from_millis(20),
            region: RegionPolicy::Fixed(region),
            slow: slow_policy(),
            ..DownloadOptions::default()
        };
        cfg.fetch = RetryPolicy {
            backoff_base: Duration::from_millis(1),
            backoff_max: Duration::from_millis(5),
            ..RetryPolicy::default()
        };
        cfg
    }
}

/// Rule 1 scaled down: below 200 KB/s for 1.5 s is slow; re-probe after 1 s.
fn slow_policy() -> SlowPolicy {
    SlowPolicy { min_bytes_per_s: 200_000, window: Duration::from_millis(1500), reprobe: Duration::from_secs(1), reclaim_after: Duration::from_secs(20) }
}

/// The ECS mirror: honours Range (serve-lib).
fn ecs() -> Behaviour {
    Behaviour { honor_range: true, ..Behaviour::default() }
}

/// `path -> [range offsets]` of the blob requests a server saw.
fn blob_gets(server: &SlowServer) -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for line in server.paths() {
        let mut it = line.split(' ');
        let (path, range) = (it.next().unwrap().to_string(), it.next().unwrap_or("-").to_string());
        if path.starts_with("v1/blobs/") {
            out.entry(path).or_default().push(range);
        }
    }
    out
}

fn installed_build(cfg: &ops::Config) -> Option<u64> {
    ops::status(&cfg.layout()).unwrap().current.map(|c| c.build_seq)
}


// ----- rule 2: China and an unstable Cloudflare -----

#[test]
fn in_china_a_hanging_tls_handshake_moves_the_fresh_install_to_the_backup_at_once() {
    // Arrange: Cloudflare accepts TCP but never completes a TLS handshake.
    let fx = Fixture::new(8);
    let primary = HangServer::start();
    let backup = fx.serve(ecs());
    let cfg = fx.config(&primary.https_base, &backup.base, Region::China);
    let started = Instant::now();

    // Act
    let result = ops::update(&cfg, &transport(), &Progress::default());

    // Assert: one failed handshake (keys.xsg) cools the primary down for the
    // whole operation: pointer, manifest and blobs go to the backup.
    let elapsed = started.elapsed();
    let (_, report) = result.expect("the install must finish from the backup");
    assert_eq!(report.blobs_fetched, fx.manifest.blobs.len());
    assert_eq!(installed_build(&cfg), Some(1));
    assert_eq!(blob_gets(&backup).len(), fx.manifest.blobs.len());
    assert!(primary.accepted() <= 2, "{} handshakes to the dead primary", primary.accepted());
    assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");
}

#[test]
fn in_china_transfers_that_break_off_after_partial_data_resume_on_the_backup_with_range() {
    // Arrange: every blob transfer from the primary breaks off after 100 KB.
    // The primary ignores Range (Pages), the backup honours it.
    let fx = Fixture::new(8);
    let after = 100_000u64;
    let primary = fx.serve(Behaviour { drop_prefix: Some(("v1/blobs/".into(), usize::MAX, after)), ..Behaviour::default() });
    let backup = fx.serve(ecs());
    let cfg = fx.config(&primary.base, &backup.base, Region::China);

    // Act
    let result = ops::update(&cfg, &transport(), &Progress::default());

    // Assert
    result.expect("the install must finish from the backup");
    assert_eq!(installed_build(&cfg), Some(1));
    let tries = blob_gets(&primary);
    let worst = tries.values().map(Vec::len).max().unwrap_or(0);
    assert!(worst <= PRIMARY_TRIES, "a blob was sent {worst} times to the broken primary: {tries:?}");
    assert!(tries.len() <= 3, "only the first blob of each worker should try the primary: {tries:?}");
    // The partial body the primary left is resumed on the backup.
    let resumed = blob_gets(&backup).values().flatten().filter(|r| **r == after.to_string()).count();
    assert!(resumed >= 1, "no Range resume on the backup: {:?}", blob_gets(&backup));
}

#[test]
fn in_china_transfers_that_stall_mid_body_move_to_the_backup_after_one_stall() {
    // Arrange: every blob transfer from the primary sends 100 KB, then goes
    // silent with the connection open (a stalled TLS session).
    let fx = Fixture::new(8);
    let primary = fx.serve(Behaviour {
        stall_after: Some(("v1/blobs/".into(), 100_000, Duration::from_secs(5))),
        ..Behaviour::default()
    });
    let backup = fx.serve(ecs());
    let cfg = fx.config(&primary.base, &backup.base, Region::China);
    let started = Instant::now();

    // Act
    let result = ops::update(&cfg, &transport(), &Progress::default());

    // Assert: one stall timeout (400 ms here, 45 s in the launcher) per
    // worker, then the backup.
    let elapsed = started.elapsed();
    result.expect("the install must finish from the backup");
    let worst = blob_gets(&primary).values().map(Vec::len).max().unwrap_or(0);
    assert!(worst <= PRIMARY_TRIES, "{:?}", blob_gets(&primary));
    assert!(elapsed < Duration::from_secs(6), "{elapsed:?}");
}

#[test]
fn in_china_one_hiccup_moves_at_most_the_backup_slots_and_cloudflare_serves_the_rest() {
    // Arrange: the primary fails one blob completely, the rest of the time
    // it is fine (1 MB/s). The backup is slow; the cooldown is short.
    let fx = Fixture::new(16);
    let bad = blob_rel_path(&fx.manifest.blobs[0].sha256);
    let primary = fx.serve(Behaviour {
        drop_prefix: Some((bad.clone(), usize::MAX, 0)),
        rate: 1_000_000,
        ..Behaviour::default()
    });
    let backup = fx.serve(Behaviour { rate: 100_000, honor_range: true, ..Behaviour::default() });
    let mut cfg = fx.config(&primary.base, &backup.base, Region::China);
    cfg.download.mirror_cooldown = Duration::from_secs(2);

    // Act
    let result = ops::update(&cfg, &transport(), &Progress::default());

    // Assert: the failed blob and at most one more go to the backup while
    // Cloudflare cools down; the other files wait for it.
    result.expect("install");
    let from_backup = blob_gets(&backup);
    assert!(from_backup.contains_key(&bad), "{from_backup:?}");
    assert!(from_backup.len() <= 2, "{} blobs went to the slow backup: {from_backup:?}", from_backup.len());
    assert!(primary.bytes() > backup.bytes() * 4, "primary {} B, backup {} B", primary.bytes(), backup.bytes());
}

#[test]
fn in_china_a_20_to_21_update_with_cloudflare_resetting_fetches_only_new_blobs_from_the_backup() {
    // Arrange: build 1 installed from a healthy primary.
    let mut fx = Fixture::new(8);
    let good = fx.serve(Behaviour::default());
    let backup = fx.serve(ecs());
    let cfg = fx.config(&good.base, &backup.base, Region::China);
    ops::update(&cfg, &DefaultTransport::new(), &Progress::default()).unwrap();
    drop(good);
    let old: Vec<String> = fx.manifest.blobs.iter().map(|b| blob_rel_path(&b.sha256)).collect();
    let next = fx.publish_update(2);
    let primary = fx.serve(Behaviour { drop_prefix: Some(("v1/".into(), usize::MAX, 150)), ..Behaviour::default() });
    let backup = fx.serve(ecs());
    let cfg = fx.config(&primary.base, &backup.base, Region::China);
    let started = Instant::now();

    // Act
    let result = ops::update(&cfg, &transport(), &Progress::default());

    // Assert
    let elapsed = started.elapsed();
    let (_, report) = result.expect("the update must finish from the backup");
    assert_eq!((report.from, report.to), (Some(1), 2));
    let fetched = blob_gets(&backup);
    let new: Vec<String> = next.blobs.iter().map(|b| blob_rel_path(&b.sha256)).filter(|p| !old.contains(p)).collect();
    assert!(!new.is_empty());
    assert!(fetched.keys().all(|p| new.contains(p)), "old blobs re-fetched: {fetched:?}");
    assert!(primary.request_count() <= 2, "{:?}", primary.paths());
    assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");
}

// ----- abroad: an unstable but fast Cloudflare stays the source -----

#[test]
fn abroad_an_unstable_but_fast_cloudflare_is_retried_and_the_backup_is_never_used() {
    // Arrange: every second request to the primary breaks off after 50 KB;
    // between failures it is fast.
    let fx = Fixture::new(8);
    let primary = fx.serve(Behaviour { drop_every: 2, drop_after: 50_000, ..Behaviour::default() });
    let backup = fx.serve(ecs());
    let cfg = fx.config(&primary.base, &backup.base, Region::Abroad);

    // Act
    let result = ops::update(&cfg, &transport(), &Progress::default());

    // Assert
    result.expect("install");
    assert_eq!(backup.request_count(), 0, "{:?}", backup.paths());
    assert_eq!(installed_build(&cfg), Some(1));
}

#[test]
fn abroad_a_hanging_cloudflare_counts_as_slow_and_moves_to_the_backup_after_the_window() {
    // Arrange: Cloudflare unreachable (handshake hangs) for a player abroad.
    let fx = Fixture::new(8);
    let primary = HangServer::start();
    let backup = fx.serve(ecs());
    let cfg = fx.config(&primary.https_base, &backup.base, Region::Abroad);
    let started = Instant::now();

    // Act
    let result = ops::update(&cfg, &transport(), &Progress::default());

    // Assert: 0 B/s for the window is "slow" (rule 1), so the install ends
    // on the backup instead of every blob paying its whole retry ladder.
    let elapsed = started.elapsed();
    result.expect("the install must finish from the backup");
    assert_eq!(blob_gets(&backup).len(), fx.manifest.blobs.len());
    assert!(elapsed < Duration::from_secs(20), "{elapsed:?}");
}

// ----- rule 1: a slow Cloudflare, and its recovery -----

#[test]
fn a_throttled_cloudflare_moves_the_remaining_work_to_the_backup_and_resumes_partials() {
    // Arrange: Cloudflare delivers 40 KB/s per connection (far below the
    // backup); the backup 1 MB/s with Range. Abroad: rule 1 applies anywhere.
    let fx = Fixture::new(10);
    let primary = fx.serve(Behaviour { rate: 40_000, ..Behaviour::default() });
    let backup = fx.serve(Behaviour { rate: 1_000_000, honor_range: true, ..Behaviour::default() });
    let mut cfg = fx.config(&primary.base, &backup.base, Region::Abroad);
    cfg.download.slow.reprobe = Duration::from_secs(60);
    let started = Instant::now();

    // Act
    let result = ops::update(&cfg, &transport(), &Progress::default());

    // Assert: after the 1.5 s window the in-flight transfers stop and go on
    // on the backup from where they were (Range), and every later file
    // comes from the backup.
    let elapsed = started.elapsed();
    result.expect("install");
    let gets = blob_gets(&backup);
    assert!(gets.len() >= fx.manifest.blobs.len() - 3, "{gets:?}");
    let resumed = gets.values().flatten().filter(|r| *r != "-").count();
    assert!(resumed >= 1, "partials were not resumed on the backup: {gets:?}");
    assert!(blob_gets(&primary).len() <= 3, "{:?}", blob_gets(&primary));
    assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");
}

#[test]
fn a_throttled_cloudflare_that_recovers_takes_the_remaining_work_back() {
    // Arrange: Cloudflare throttled to 40 KB/s for its first 2.5 s, then
    // fast; the backup is slow (100 KB/s, like the 1 Mbit/s mirror).
    let fx = Fixture::new(24);
    let primary = fx.serve(Behaviour { rate_until: Some((Duration::from_millis(2500), 40_000)), ..Behaviour::default() });
    let backup = fx.serve(Behaviour { rate: 100_000, honor_range: true, ..Behaviour::default() });
    let cfg = fx.config(&primary.base, &backup.base, Region::Abroad);

    // Act
    let result = ops::update(&cfg, &transport(), &Progress::default());

    // Assert: the backup was used while Cloudflare was slow, then a probe
    // found it fast again and it delivered most of the install.
    result.expect("install");
    assert!(!blob_gets(&backup).is_empty(), "the slow phase must have used the backup");
    assert!(primary.bytes() > backup.bytes() * 2, "primary {} B, backup {} B", primary.bytes(), backup.bytes());
    let late = primary.paths().iter().filter(|p| p.starts_with("v1/blobs/")).count();
    assert!(late > fx.manifest.blobs.len() / 2, "Cloudflare did not take the work back");
}

#[test]
fn a_slow_but_working_backup_is_never_abandoned() {
    // Arrange: the primary refuses connections; the backup delivers each
    // blob far slower than the stall / first-byte limits, but steadily.
    let fx = Fixture::new(6);
    let backup = fx.serve(Behaviour { rate: 150_000, honor_range: true, ..Behaviour::default() });
    let cfg = fx.config(REFUSED, &backup.base, Region::China);

    // Act
    let result = ops::update(&cfg, &transport(), &Progress::default());

    // Assert: every blob was fetched by exactly one request.
    result.expect("the install must finish from the slow backup");
    let gets = blob_gets(&backup);
    assert_eq!(gets.len(), fx.manifest.blobs.len());
    assert!(gets.values().all(|r| r.len() == 1), "{gets:?}");
}

// ----- region detection -----

#[test]
fn the_region_comes_from_cloudflare_trace_and_else_from_the_system_hint_plus_the_backup() {
    // Arrange: a primary that serves a Cloudflare trace, one that does not,
    // and a reachable backup.
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("cdn-cgi")).unwrap();
    fs::write(dir.path().join("cdn-cgi/trace"), "h=dl\nloc=CN\ncolo=HKG\n").unwrap();
    fs::create_dir_all(dir.path().join("v1")).unwrap();
    fs::write(dir.path().join("v1/keys.xsg"), "k").unwrap();
    let traced = SlowServer::start(dir.path(), Behaviour::default());
    let untraced = HangServer::start();
    let t = transport();
    let hint = Some("system time zone Asia/Shanghai".to_string());

    // Act
    let by_trace = xlqy_launcher_core::region::decide(&t, Some(&traced.base), None, &None).0;
    let by_hint = xlqy_launcher_core::region::decide(&t, Some(&untraced.https_base), Some(&traced.base), &hint).0;
    let no_hint = xlqy_launcher_core::region::decide(&t, Some(&untraced.https_base), Some(&traced.base), &None).0;
    let no_backup = xlqy_launcher_core::region::decide(&t, Some(&untraced.https_base), Some(REFUSED), &hint).0;

    // Assert
    assert_eq!((by_trace, by_hint, no_hint, no_backup), (Region::China, Region::China, Region::Abroad, Region::Abroad));
}

/// A launcher payload whose executable prints `build=<n>`.
fn launcher_tree(dir: &Path, build: u64) {
    let exe = dir.join(LAUNCHER_EXE_REL);
    fs::create_dir_all(exe.parent().unwrap()).unwrap();
    fs::write(&exe, format!("#!/bin/sh\necho build={build}\n{}", "#".repeat(200_000))).unwrap();
    if cfg!(not(windows)) {
        let res = dir.join(LAUNCHER_APP).join("Contents/Resources");
        fs::create_dir_all(&res).unwrap();
        fs::write(res.join("icon.icns"), noise(600_000, build)).unwrap();
    }
}

#[test]
fn in_china_launcher_self_update_with_cloudflare_unreachable_stages_from_the_backup() {
    // Arrange: a launcher build on the channel; the first ever start (no
    // remembered mirrors): only the configured (built-in) backup is known.
    let dir = tempfile::tempdir().unwrap();
    let mut publisher = Publisher::new(dir.path());
    publisher.params = PackParams { blob_target_decoded: 256 * 1024, ..PackParams::default() };
    let tree = dir.path().join("payload");
    launcher_tree(&tree, 7);
    let manifest = publisher.publish_as(Product::Launcher, &tree, 7, &[], LAUNCHER_EXE_REL);
    let site = dir.path().join("site");
    publisher.assemble(&site);
    let primary = HangServer::start();
    let backup = SlowServer::start(&site, ecs());
    let paths = InstallPaths::under(&dir.path().join("home"));
    let mut game = config(&paths.game_root(), vec![primary.https_base.clone()], publisher.roots());
    game.backup_urls = vec![backup.base.clone()];
    game.download.region = RegionPolicy::Fixed(Region::China);
    game.fetch.attempts = 4;
    game.fetch.primary_rounds = 2;
    game.download.attempts_per_mirror = 8;
    let cfg = launcher_config(&paths, &game);
    let started = Instant::now();

    // Act
    let staged = selfupdate::stage(&cfg, &transport(), &Progress::default());

    // Assert
    let elapsed = started.elapsed();
    let staged = staged.expect("the launcher build must be staged from the backup");
    assert_eq!(staged.build_seq, 7);
    assert_eq!(blob_gets(&backup).len(), manifest.blobs.len());
    assert!(primary.accepted() <= 2, "{} handshakes to the dead primary", primary.accepted());
    assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");
}

// ----- two backup nodes (ECS + Tokyo) used together -----

impl Fixture {
    fn config2(&self, primary: &str, a: &str, b: &str, region: Region) -> ops::Config {
        let mut cfg = self.config(primary, a, region);
        cfg.backup_urls = vec![a.into(), b.into()];
        cfg
    }
}

#[test]
fn with_cloudflare_down_both_backups_share_the_blobs() {
    // Arrange: China, Cloudflare unreachable; two equal backups.
    let fx = Fixture::new(16);
    let primary = HangServer::start();
    let ecs_node = fx.serve(Behaviour { rate: 300_000, honor_range: true, ..Behaviour::default() });
    let tokyo = fx.serve(Behaviour { rate: 300_000, honor_range: true, ..Behaviour::default() });
    let mut cfg = fx.config2(&primary.https_base, &ecs_node.base, &tokyo.base, Region::China);
    cfg.download.concurrency = 4;

    // Act
    let result = ops::update(&cfg, &transport(), &Progress::default());

    // Assert: each blob from exactly one node, both nodes busy.
    result.expect("install");
    let (a, b) = (blob_gets(&ecs_node), blob_gets(&tokyo));
    assert_eq!(a.len() + b.len(), fx.manifest.blobs.len(), "{a:?} {b:?}");
    assert!(a.len() >= 4 && b.len() >= 4, "ecs {} tokyo {}", a.len(), b.len());
}

#[test]
fn a_dead_backup_node_leaves_its_blobs_to_the_other() {
    // Arrange: Cloudflare unreachable; the first backup refuses connections.
    let fx = Fixture::new(10);
    let primary = HangServer::start();
    let tokyo = fx.serve(ecs());
    let cfg = fx.config2(&primary.https_base, REFUSED, &tokyo.base, Region::China);
    let started = Instant::now();

    // Act
    let result = ops::update(&cfg, &transport(), &Progress::default());

    // Assert
    let elapsed = started.elapsed();
    result.expect("the other backup must deliver everything");
    assert_eq!(blob_gets(&tokyo).len(), fx.manifest.blobs.len());
    assert_eq!(installed_build(&cfg), Some(1));
    assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");
}

#[test]
fn a_slow_backup_node_takes_fewer_blobs_than_the_fast_one() {
    // Arrange: Cloudflare unreachable; one backup 1 MB/s, the other 40 KB/s.
    let fx = Fixture::new(16);
    let primary = HangServer::start();
    let slow = fx.serve(Behaviour { rate: 40_000, honor_range: true, ..Behaviour::default() });
    let fast = fx.serve(Behaviour { rate: 1_000_000, honor_range: true, ..Behaviour::default() });
    let mut cfg = fx.config2(&primary.https_base, &slow.base, &fast.base, Region::China);
    cfg.download.concurrency = 4;

    // Act
    let result = ops::update(&cfg, &transport(), &Progress::default());

    // Assert: the fast node pulls most of the queue.
    result.expect("install");
    let (s, f) = (blob_gets(&slow).len(), blob_gets(&fast).len());
    assert_eq!(s + f, fx.manifest.blobs.len());
    assert!(f >= 3 * s, "fast {f} vs slow {s}");
}

#[test]
fn cloudflare_recovering_mid_download_takes_the_work_back_from_both_backups() {
    // Arrange: Cloudflare throttled for its first 2.5 s, then fast; two slow
    // backups (100 KB/s each).
    let fx = Fixture::new(24);
    let primary = fx.serve(Behaviour { rate_until: Some((Duration::from_millis(2500), 40_000)), ..Behaviour::default() });
    let a = fx.serve(Behaviour { rate: 100_000, honor_range: true, ..Behaviour::default() });
    let b = fx.serve(Behaviour { rate: 100_000, honor_range: true, ..Behaviour::default() });
    let mut cfg = fx.config2(&primary.base, &a.base, &b.base, Region::Abroad);
    cfg.download.concurrency = 4;

    // Act
    let result = ops::update(&cfg, &transport(), &Progress::default());

    // Assert
    result.expect("install");
    let (ga, gb) = (blob_gets(&a), blob_gets(&b));
    assert!(!ga.is_empty() && !gb.is_empty(), "both backups should serve while CF is slow: {ga:?} {gb:?}");
    assert!(primary.bytes() > (a.bytes() + b.bytes()) * 2, "primary {} B, backups {} B", primary.bytes(), a.bytes() + b.bytes());
    assert_eq!(installed_build(&cfg), Some(1));
}

#[test]
fn in_china_the_pointer_skips_a_primary_that_just_failed_for_keys() {
    // Arrange: Cloudflare hangs; nothing remembered (first start).
    let fx = Fixture::new(2);
    let primary = HangServer::start();
    let backup = fx.serve(ecs());
    let cfg = fx.config(&primary.https_base, &backup.base, Region::China);

    // Act
    let quick = ops::check_pointer(&cfg, &transport(), &Progress::default());

    // Assert: one handshake (keys.xsg), the pointer goes straight to the backup.
    quick.expect("check via the backup");
    assert_eq!(primary.accepted(), 1);
}

#[test]
fn in_china_a_file_left_on_the_slow_backup_returns_to_cloudflare_once_it_is_usable_again() {
    // Arrange: Cloudflare fails the first request for one blob (a hiccup),
    // then is fine; the backup is very slow (that blob alone would take
    // ~7 s there). Short cooldown and reclaim threshold.
    let fx = Fixture::new(4);
    let bad = blob_rel_path(&fx.manifest.blobs[0].sha256);
    let primary = fx.serve(Behaviour { drop_prefix: Some((bad.clone(), 1, 0)), ..Behaviour::default() });
    let backup = fx.serve(Behaviour { rate: 40_000, honor_range: true, ..Behaviour::default() });
    let mut cfg = fx.config(&primary.base, &backup.base, Region::China);
    cfg.download.mirror_cooldown = Duration::from_millis(500);
    cfg.download.slow.reclaim_after = Duration::from_secs(2);
    let started = Instant::now();

    // Act
    let result = ops::update(&cfg, &transport(), &Progress::default());

    // Assert: the blob started on the backup but finished on Cloudflare.
    let elapsed = started.elapsed();
    result.expect("install");
    assert!(blob_gets(&backup).contains_key(&bad), "{:?}", backup.paths());
    assert!(blob_gets(&primary).get(&bad).map_or(0, Vec::len) >= 2, "{:?}", primary.paths());
    assert!(elapsed < Duration::from_secs(4), "{elapsed:?}");
}
