//! Mirror tiers (design §4.9): the slow backup mirror (≈ 1 Mbit/s shared
//! by all players) is a true fallback. Every file tries the primary
//! (Cloudflare) first; the backup serves a file only after that file
//! failed on the primary. Real HTTP through the default transport against
//! in-process servers (`common::slow_http`).

mod common;

use std::fs;
use std::path::Path;
use std::time::Duration;

use common::slow_http::{Behaviour, SlowServer};
use common::{config, noise, Publisher, GAME};
use xlqy_dist_core::model::{Manifest, PackParams};
use xlqy_dist_core::store::blob_rel_path;
use xlqy_launcher_core::error::{kind_of, Kind};
use xlqy_launcher_core::layout::Layout;
use xlqy_launcher_core::ops;
use xlqy_launcher_core::progress::Progress;
use xlqy_launcher_core::transport::DefaultTransport;

/// Nothing listens here: connections are refused at once.
const DOWN: &str = "http://127.0.0.1:1/";

fn small_tree(root: &Path) {
    fs::create_dir_all(root.join("app/bin")).unwrap();
    fs::create_dir_all(root.join("content/assets")).unwrap();
    fs::write(root.join(GAME), "#!/bin/sh\nexit 0\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(root.join(GAME), fs::Permissions::from_mode(0o755)).unwrap();
    }
    for i in 0..6u64 {
        fs::write(root.join(format!("content/assets/p{i}.bin")), noise(300_000, 40 + i)).unwrap();
    }
}

/// One published build (several blobs), served from `<dir>/site`.
struct Fixture {
    dir: tempfile::TempDir,
    publisher: Publisher,
    manifest: Manifest,
}

impl Fixture {
    fn new(backups_in_pointer: &[String]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut publisher = Publisher::new(dir.path());
        publisher.params = PackParams { blob_target_decoded: 256 * 1024, ..PackParams::default() };
        publisher.backup_base_urls = backups_in_pointer.to_vec();
        small_tree(&dir.path().join("tree"));
        let manifest = publisher.publish(&dir.path().join("tree"), 1, &[]);
        publisher.assemble(&dir.path().join("site"));
        assert!(manifest.blobs.len() >= 3, "want several blobs");
        Self { dir, publisher, manifest }
    }

    fn site(&self) -> std::path::PathBuf {
        self.dir.path().join("site")
    }

    fn serve(&self, b: Behaviour) -> SlowServer {
        SlowServer::start(&self.site(), b)
    }

    fn config(&self, primary: &str, backup: &str) -> ops::Config {
        let mut cfg = config(&self.dir.path().join("game"), vec![primary.into()], self.publisher.roots());
        cfg.backup_urls = vec![backup.into()];
        cfg
    }

    fn blob_path(&self, i: usize) -> String {
        blob_rel_path(&self.manifest.blobs[i].sha256)
    }
}

fn blob_requests(server: &SlowServer) -> Vec<String> {
    let mut v: Vec<String> = server
        .paths()
        .into_iter()
        .filter_map(|p| p.split(' ').next().map(str::to_string))
        .filter(|p| p.starts_with("v1/blobs/"))
        .collect();
    v.sort();
    v.dedup();
    v
}

#[test]
fn a_working_primary_means_the_backup_is_never_contacted() {
    // Arrange
    let fx = Fixture::new(&[]);
    let primary = fx.serve(Behaviour::default());
    let backup = fx.serve(Behaviour::default());
    let cfg = fx.config(&primary.base, &backup.base);

    // Act
    let (_, report) = ops::update(&cfg, &DefaultTransport::new(), &Progress::default()).unwrap();
    ops::check_pointer(&cfg, &DefaultTransport::new(), &Progress::default()).unwrap();

    // Assert
    assert_eq!(report.blobs_fetched, fx.manifest.blobs.len());
    assert_eq!(backup.request_count(), 0, "{:?}", backup.paths());
}

#[test]
fn a_blob_the_primary_fails_comes_from_the_backup_and_only_that_blob() {
    // Arrange: the primary answers 404 for one blob (a file it lacks).
    let fx = Fixture::new(&[]);
    let missing = fx.blob_path(0);
    let primary = fx.serve(Behaviour { not_found_prefix: Some(missing.clone()), ..Behaviour::default() });
    let backup = fx.serve(Behaviour::default());
    let cfg = fx.config(&primary.base, &backup.base);

    // Act
    let (_, report) = ops::update(&cfg, &DefaultTransport::new(), &Progress::default()).unwrap();

    // Assert
    assert_eq!(report.blobs_fetched, fx.manifest.blobs.len());
    assert_eq!(backup.paths().iter().map(|p| p.split(' ').next().unwrap()).collect::<Vec<_>>(), vec![missing.as_str()]);
    let from_primary = blob_requests(&primary);
    assert_eq!(from_primary.len(), fx.manifest.blobs.len(), "{from_primary:?}");
}

#[test]
fn with_the_primary_down_the_install_completes_from_the_backup() {
    // Arrange
    let fx = Fixture::new(&[]);
    let backup = fx.serve(Behaviour::default());
    let cfg = fx.config(DOWN, &backup.base);

    // Act
    let (release, report) = ops::update(&cfg, &DefaultTransport::new(), &Progress::default()).unwrap();

    // Assert
    assert_eq!(report.blobs_fetched, fx.manifest.blobs.len());
    assert_eq!(blob_requests(&backup).len(), fx.manifest.blobs.len());
    assert_eq!(release.mirrors, vec![DOWN.to_string()]);
    assert_eq!(release.backup_mirrors, vec![backup.base.clone()]);
    let status = ops::status(&cfg.layout()).unwrap();
    assert_eq!(status.current.map(|c| c.build_seq), Some(1));
}

#[test]
fn after_a_host_level_failure_other_blobs_skip_the_primary_during_the_cooldown() {
    // Arrange: every blob request to the primary times out; one worker.
    let fx = Fixture::new(&[]);
    let primary = fx.serve(Behaviour {
        stall_prefix: Some(("v1/blobs/".into(), Duration::from_secs(3))),
        ..Behaviour::default()
    });
    let backup = fx.serve(Behaviour::default());
    let mut cfg = fx.config(&primary.base, &backup.base);
    cfg.download.concurrency = 1;
    // Cooling primaries are routed around in China (download policy rule 2).
    cfg.download.region = xlqy_launcher_core::region::RegionPolicy::Fixed(xlqy_launcher_core::region::Region::China);
    let transport = DefaultTransport::with_timeouts(
        Duration::from_secs(5),
        Duration::from_millis(300),
        Duration::from_secs(5),
    );

    // Act
    let (_, report) = ops::update(&cfg, &transport, &Progress::default()).unwrap();

    // Assert: only the first blob was tried on the primary (its 2 attempts).
    assert_eq!(report.blobs_fetched, fx.manifest.blobs.len());
    assert_eq!(blob_requests(&primary).len(), 1, "{:?}", primary.paths());
    assert_eq!(blob_requests(&backup).len(), fx.manifest.blobs.len());
}

#[test]
fn a_pointer_timeout_on_the_primary_falls_back_to_the_backup() {
    // Arrange: the primary serves keys.xsg but never answers for the pointer
    // in time (a Cloudflare TLS / first-byte timeout during 检查更新).
    let fx = Fixture::new(&[]);
    let primary = fx.serve(Behaviour {
        stall_prefix: Some(("v1/channels/".into(), Duration::from_secs(3))),
        ..Behaviour::default()
    });
    let backup = fx.serve(Behaviour::default());
    let cfg = fx.config(&primary.base, &backup.base);
    let transport = DefaultTransport::with_timeouts(
        Duration::from_secs(5),
        Duration::from_millis(400),
        Duration::from_secs(5),
    );

    // Act
    let quick = ops::check_pointer(&cfg, &transport, &Progress::default());

    // Assert
    let quick = quick.expect("the check must succeed via the backup, not end as offline");
    assert!(quick.update_available);
    let backup_paths: Vec<String> = backup.paths();
    assert!(backup_paths.iter().all(|p| p.starts_with("v1/channels/")), "{backup_paths:?}");
    assert!(primary.paths().iter().any(|p| p.starts_with("v1/keys.xsg")));
}

#[test]
fn a_corrupt_blob_from_the_backup_is_rejected() {
    // Arrange: the primary lacks one blob; the backup serves it corrupted.
    let fx = Fixture::new(&[]);
    let target = fx.blob_path(1);
    let primary = fx.serve(Behaviour { not_found_prefix: Some(target.clone()), ..Behaviour::default() });
    let backup = fx.serve(Behaviour { corrupt_prefix: Some(target.clone()), ..Behaviour::default() });
    let cfg = fx.config(&primary.base, &backup.base);

    // Act
    let result = ops::update(&cfg, &DefaultTransport::new(), &Progress::default());

    // Assert
    let err = result.unwrap_err();
    assert_eq!(kind_of(&err), Kind::Integrity, "{err:#}");
    let cached = Layout::new(&cfg.root).blob_cache().join(format!(
        "{}.xblob",
        xlqy_dist_core::hex_hash(&fx.manifest.blobs[1].sha256)
    ));
    assert!(!cached.exists());
    assert!(ops::status(&cfg.layout()).unwrap().current.is_none());
}

#[test]
fn a_backup_named_only_by_the_signed_pointer_is_remembered_and_used_later() {
    // Arrange: no configured backup; the pointer's `backup_base_urls`
    // names it. The first check works on the primary; then it goes down.
    let dir_backup = tempfile::tempdir().unwrap();
    let backup_site = dir_backup.path().join("site");
    let backup = SlowServer::start(&backup_site, Behaviour::default());
    let fx = Fixture::new(&[backup.base.clone()]);
    copy_tree(&fx.site(), &backup_site);
    let primary = fx.serve(Behaviour::default());
    let mut cfg = config(&fx.dir.path().join("game"), vec![primary.base.clone()], fx.publisher.roots());
    ops::check_pointer(&cfg, &DefaultTransport::new(), &Progress::default()).unwrap();
    let layout = cfg.layout();
    cfg.base_urls = vec![DOWN.into()];

    // Act
    let quick = ops::check_pointer(&cfg, &DefaultTransport::new(), &Progress::default());

    // Assert
    assert!(quick.is_ok(), "{:#}", quick.unwrap_err());
    assert_eq!(ops::remembered_backups(&layout), vec![backup.base.clone()]);
    // What a build-4 launcher reads from mirrors.txt (`base_url=` lines):
    // never the backup.
    assert!(ops::remembered_mirrors(&layout).iter().all(|m| *m != backup.base));
    assert!(backup.request_count() >= 2);
}

#[test]
fn an_out_of_date_backup_pointer_is_rejected_as_offline_not_as_a_signature_alarm() {
    // Arrange: the backup still serves seq 1; the player accepted seq 2.
    let mut fx = Fixture::new(&[]);
    let old_site = fx.dir.path().join("site-seq1");
    fs::rename(&fx.site(), &old_site).unwrap();
    fs::write(fx.dir.path().join("tree/content/assets/p0.bin"), noise(300_000, 999)).unwrap();
    fx.publisher.manifests.clear(); // custom pack params: no incremental build
    fx.publisher.publish(&fx.dir.path().join("tree"), 2, &[]);
    fx.publisher.assemble(&fx.site());
    let primary = fx.serve(Behaviour::default());
    let backup = SlowServer::start(&old_site, Behaviour::default());
    let mut cfg = fx.config(&primary.base, &backup.base);
    ops::check_pointer(&cfg, &DefaultTransport::new(), &Progress::default()).unwrap();
    cfg.base_urls = vec![DOWN.into()];

    // Act
    let result = ops::check_pointer(&cfg, &DefaultTransport::new(), &Progress::default());

    // Assert: still rejected (replay rules unchanged), but as a network problem.
    let err = result.unwrap_err();
    assert_eq!(kind_of(&err), Kind::Network, "{err:#}");
    assert!(format!("{err:#}").contains("out-of-date"), "{err:#}");
    assert!(backup.paths().iter().any(|p| p.starts_with("v1/channels/")));
}

fn copy_tree(from: &Path, to: &Path) {
    for entry in walk(from) {
        let rel = entry.strip_prefix(from).unwrap();
        let dest = to.join(rel);
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        fs::copy(&entry, dest).unwrap();
    }
}

fn walk(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for e in fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(walk(&p));
        } else {
            out.push(p);
        }
    }
    out
}
