//! Slow, high-latency and flaky links (players in mainland China reach the
//! CDN with 0.3–1.5 s TTFB and a few hundred KB/s). Real HTTP through the
//! default transport against an in-process server (`common::slow_http`).
//!
//! Regression for: the window's start-up check gave up after 5 s per
//! request (10 s for 检查更新) and fetched the ≈ 5 MB game manifest every
//! time, so on such a link it always ended as 离线 and the old installed
//! build was started even after the launcher had updated itself.

mod common;

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use common::slow_http::{Behaviour, SlowServer};
use common::{config, noise, Publisher, GAME};
use xlqy_dist_core::model::{PackParams, Product};
use xlqy_launcher_core::ops;
use xlqy_launcher_core::paths::{InstallPaths, LAUNCHER_APP, LAUNCHER_EXE_REL};
use xlqy_launcher_core::progress::Progress;
use xlqy_launcher_core::selfupdate::{self, launcher_config, Applied};
use xlqy_launcher_core::transport::{DefaultTransport, Transport};

/// A small game tree: launch script + six 300 KB incompressible files.
fn small_tree(root: &Path, variant: u64) {
    fs::create_dir_all(root.join("app/bin")).unwrap();
    fs::create_dir_all(root.join("content/assets")).unwrap();
    fs::write(root.join(GAME), "#!/bin/sh\nexit 0\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(root.join(GAME), fs::Permissions::from_mode(0o755)).unwrap();
    }
    for i in 0..6u64 {
        let seed = if i == 0 { 900 + variant } else { 10 + i };
        fs::write(root.join(format!("content/assets/p{i}.bin")), noise(300_000, seed)).unwrap();
    }
    fs::write(root.join("content/version.txt"), format!("v{variant}")).unwrap();
}

/// Publisher packing ~one file per blob, so a build has several blobs.
fn publisher(dir: &Path) -> Publisher {
    let mut p = Publisher::new(dir);
    p.params = PackParams {
        blob_target_decoded: 256 * 1024,
        ..PackParams::default()
    };
    p
}

/// China-like: 1 s before the first byte, 300 KB/s.
fn china() -> Behaviour {
    Behaviour {
        latency: Duration::from_millis(1000),
        rate: 300_000,
        ..Behaviour::default()
    }
}

#[test]
fn a_body_slower_than_the_old_five_second_budget_is_not_cut_off() {
    // Arrange: 1.6 MB at 300 KB/s + 1 s latency is ≈ 6.3 s for one GET.
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("big.xblob"), noise(1_600_000, 7)).unwrap();
    let server = SlowServer::start(dir.path(), china());
    let started = Instant::now();

    // Act
    let body = DefaultTransport::new().get(&format!("{}big.xblob", server.base), 2_000_000);

    // Assert
    assert_eq!(body.unwrap().len(), 1_600_000);
    assert!(started.elapsed() > Duration::from_secs(5), "the server must really be slow");
}

#[test]
fn install_then_quick_check_complete_on_a_slow_high_latency_link() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let mut publisher = publisher(dir.path());
    small_tree(&dir.path().join("tree"), 1);
    publisher.publish(&dir.path().join("tree"), 1, &[]);
    publisher.assemble(&dir.path().join("site"));
    let server = SlowServer::start(&dir.path().join("site"), china());
    let cfg = config(&dir.path().join("game"), vec![server.base.clone()], publisher.roots());
    ops::update(&cfg, &DefaultTransport::new(), &Progress::default()).unwrap();
    let before = server.request_count();

    // Act
    let quick = ops::check_pointer(&cfg, &DefaultTransport::new(), &Progress::default()).unwrap();

    // Assert: up to date, from keys.xsg + the pointer alone.
    assert!(!quick.update_available);
    assert_eq!(quick.installed.map(|i| i.build_seq), Some(1));
    assert_eq!(server.request_count() - before, 2);
}

#[test]
fn full_check_of_an_installed_build_reuses_the_local_manifest() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let mut publisher = publisher(dir.path());
    small_tree(&dir.path().join("tree"), 1);
    publisher.publish(&dir.path().join("tree"), 1, &[]);
    publisher.assemble(&dir.path().join("site"));
    let server = SlowServer::start(&dir.path().join("site"), Behaviour::default());
    let cfg = config(&dir.path().join("game"), vec![server.base.clone()], publisher.roots());
    ops::update(&cfg, &DefaultTransport::new(), &Progress::default()).unwrap();
    let before = server.paths().len();

    // Act
    let check = ops::check(&cfg, &DefaultTransport::new(), &Progress::default()).unwrap();

    // Assert
    assert!(!check.update_available);
    let after: Vec<String> = server.paths()[before..].to_vec();
    assert_eq!(after.len(), 2, "{after:?}");
    assert!(after.iter().all(|p| !p.starts_with("v1/manifests/")), "{after:?}");
}

#[test]
fn flaky_link_install_completes_with_retries() {
    // Arrange: every 3rd connection breaks off after 64 KB.
    let dir = tempfile::tempdir().unwrap();
    let mut publisher = publisher(dir.path());
    small_tree(&dir.path().join("tree"), 1);
    publisher.publish(&dir.path().join("tree"), 1, &[]);
    publisher.assemble(&dir.path().join("site"));
    let server = SlowServer::start(
        &dir.path().join("site"),
        Behaviour { drop_every: 3, drop_after: 64 * 1024, ..Behaviour::default() },
    );
    let cfg = config(&dir.path().join("game"), vec![server.base.clone()], publisher.roots());
    let mut cfg = cfg;
    cfg.download.attempts_per_mirror = 6;
    cfg.fetch.attempts = 4;
    let progress = Progress::default();

    // Act
    let (_, report) = ops::update(&cfg, &DefaultTransport::new(), &progress).unwrap();

    // Assert
    assert_eq!(report.to, 1);
    assert!(progress.snapshot().retries > 0, "the flaky server must have broken some transfers");
    let verified = ops::verify(&cfg, None, &Progress::default()).unwrap();
    assert!(verified.bad.is_empty());
}

#[test]
fn small_files_are_retried_when_the_first_attempts_fail() {
    // Arrange: requests 1 and 2 (keys.xsg twice) break off immediately.
    let dir = tempfile::tempdir().unwrap();
    let mut publisher = publisher(dir.path());
    small_tree(&dir.path().join("tree"), 1);
    publisher.publish(&dir.path().join("tree"), 1, &[]);
    publisher.assemble(&dir.path().join("site"));
    let server = SlowServer::start(
        &dir.path().join("site"),
        Behaviour { drop_every: 1, drop_after: 0, ..Behaviour::default() },
    );
    let mut cfg = config(&dir.path().join("game"), vec![server.base.clone()], publisher.roots());
    cfg.fetch.attempts = 3;
    let progress = Progress::default();

    // Act: everything breaks, so the check must fail as a network error...
    let result = ops::check_pointer(&cfg, &DefaultTransport::new(), &progress);

    // Assert: ...after one attempt per round, not after the first failure.
    let err = result.unwrap_err();
    assert_eq!(xlqy_launcher_core::error::kind_of(&err), xlqy_launcher_core::error::Kind::Network);
    assert_eq!(server.request_count(), 3);
    assert_eq!(progress.snapshot().retries, 2);
}

#[test]
fn a_range_capable_mirror_resumes_a_broken_blob() {
    // Arrange: every 4th request (the 1st blob GET is request 4) breaks off
    // after 100,000 bytes; one worker keeps the order deterministic.
    let dir = tempfile::tempdir().unwrap();
    let mut publisher = publisher(dir.path());
    small_tree(&dir.path().join("tree"), 1);
    publisher.publish(&dir.path().join("tree"), 1, &[]);
    publisher.assemble(&dir.path().join("site"));
    let server = SlowServer::start(
        &dir.path().join("site"),
        Behaviour { drop_every: 4, drop_after: 100_000, honor_range: true, ..Behaviour::default() },
    );
    let mut cfg = config(&dir.path().join("game"), vec![server.base.clone()], publisher.roots());
    cfg.download.concurrency = 1;
    cfg.download.attempts_per_mirror = 4;
    cfg.fetch.attempts = 4;

    // Act
    let (_, report) = ops::update(&cfg, &DefaultTransport::new(), &Progress::default()).unwrap();

    // Assert: broken blobs were resumed at 100,000 bytes, never refetched
    // whole: the completed attempts brought exactly the missing bytes.
    let ranged: Vec<String> =
        server.paths().into_iter().filter(|p| p.starts_with("v1/blobs/") && !p.ends_with(" -")).collect();
    assert!(!ranged.is_empty(), "{:?}", server.paths());
    assert!(ranged.iter().all(|p| p.ends_with(" 100000")), "{ranged:?}");
    let site_bytes: u64 = common::site_blobs(&dir.path().join("site"))
        .iter()
        .map(|p| fs::metadata(p).unwrap().len())
        .sum();
    assert_eq!(report.bytes_fetched, site_bytes - 100_000 * ranged.len() as u64);
}

#[test]
fn remembered_signed_mirror_answers_when_the_configured_base_is_down() {
    // Arrange: the pointer names the mirror; the first check goes through
    // the configured base, later the configured base is unreachable.
    let dir = tempfile::tempdir().unwrap();
    let mut publisher = publisher(dir.path());
    let mirror = SlowServer::start(&dir.path().join("site"), Behaviour::default());
    small_tree(&dir.path().join("tree"), 1);
    publisher.publish(&dir.path().join("tree"), 1, &[mirror.base.clone()]);
    publisher.assemble(&dir.path().join("site"));
    let primary = SlowServer::start(&dir.path().join("site"), Behaviour::default());
    let game = dir.path().join("game");
    let first = config(&game, vec![primary.base.clone()], publisher.roots());
    ops::check_pointer(&first, &DefaultTransport::new(), &Progress::default()).unwrap();
    drop(primary);
    let down = config(&game, vec!["http://127.0.0.1:9/".into()], publisher.roots());

    // Act
    let quick = ops::check_pointer(&down, &DefaultTransport::new(), &Progress::default());

    // Assert
    assert!(quick.unwrap().update_available);
    assert!(mirror.request_count() >= 2);
}

/// A launcher payload whose executable prints `build=<n>`.
fn launcher_tree(dir: &Path, build: u64) {
    let exe = dir.join(LAUNCHER_EXE_REL);
    fs::create_dir_all(exe.parent().unwrap()).unwrap();
    fs::write(&exe, format!("#!/bin/sh\necho build={build}\n")).unwrap();
}

#[test]
fn after_a_self_update_the_new_launcher_updates_the_old_game() {
    // Arrange: launcher 1 + game 1 installed; the site then publishes
    // launcher 2 + game 2 together (like 0.7.0: launcher build 2 + game 9).
    let dir = tempfile::tempdir().unwrap();
    let work = dir.path();
    // Default packing: incremental builds require it (prior index).
    let mut publisher = Publisher::new(work);
    let paths = InstallPaths::under(&work.join("home"));
    launcher_tree(&work.join("l1"), 1);
    publisher.publish_as(Product::Launcher, &work.join("l1"), 1, &[], LAUNCHER_EXE_REL);
    small_tree(&work.join("g1"), 1);
    publisher.publish(&work.join("g1"), 1, &[]);
    publisher.assemble(&work.join("site1"));
    let site1 = SlowServer::start(&work.join("site1"), Behaviour::default());
    let mut game1 = config(&paths.game_root(), vec![site1.base.clone()], publisher.roots());
    game1.launcher_build_seq = 1;
    let staged1 = selfupdate::stage(&launcher_config(&paths, &game1), &DefaultTransport::new(), &Progress::default()).unwrap();
    selfupdate::place(&paths, &staged1).unwrap();
    ops::update(&game1, &DefaultTransport::new(), &Progress::default()).unwrap();
    drop(site1);

    launcher_tree(&work.join("l2"), 2);
    publisher.publish_as(Product::Launcher, &work.join("l2"), 2, &[], LAUNCHER_EXE_REL);
    small_tree(&work.join("g2"), 2);
    publisher.publish(&work.join("g2"), 2, &[]);
    publisher.assemble(&work.join("site2"));
    let site2 = SlowServer::start(
        &work.join("site2"),
        Behaviour { drop_every: 5, drop_after: 50_000, ..china() },
    );
    // Launcher 1 sees the update and swaps in launcher 2.
    let mut old = config(&paths.game_root(), vec![site2.base.clone()], publisher.roots());
    old.launcher_build_seq = 1;
    old.download.attempts_per_mirror = 6;
    old.fetch.attempts = 4;
    let staged2 = selfupdate::stage(&launcher_config(&paths, &old), &DefaultTransport::new(), &Progress::default()).unwrap();
    assert_eq!(selfupdate::apply(&paths, &staged2, 1).unwrap(), Applied::Swapped { from: 1, to: 2 });
    assert!(fs::read_to_string(paths.installed_exe()).unwrap().contains("build=2"));
    assert!(paths.app_dir.join(LAUNCHER_APP).exists());

    // Launcher 2 starts (same settings / game root, its own build seq).
    let mut new = config(&paths.game_root(), vec![site2.base.clone()], publisher.roots());
    new.launcher_build_seq = 2;
    new.download.attempts_per_mirror = 6;
    new.fetch.attempts = 4;
    let quick = ops::check_pointer(&new, &DefaultTransport::new(), &Progress::default()).unwrap();
    assert_eq!((quick.installed.as_ref().map(|i| i.build_seq), quick.pointer.entry.build_seq), (Some(1), 2));
    assert!(quick.update_available);

    // Act
    let (_, report) = ops::update(&new, &DefaultTransport::new(), &Progress::default()).unwrap();

    // Assert
    assert_eq!((report.from, report.to), (Some(1), 2));
    let status = ops::status(&new.layout()).unwrap();
    assert_eq!(status.current.map(|c| c.build_seq), Some(2));
    let again = ops::check_pointer(&new, &DefaultTransport::new(), &Progress::default()).unwrap();
    assert!(!again.update_available);
}
