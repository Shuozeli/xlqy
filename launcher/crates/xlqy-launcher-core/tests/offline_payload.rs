//! Offline payload ("完整版", docs/offline-bundle.md): installing from a
//! payload made by `xlqy_dist_core::offline::make_payload` out of a local
//! site, with the network unreachable or partly needed, and the delta
//! update afterwards.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::Result;
use common::*;
use xlqy_dist_core::model::{Manifest, Product};
use xlqy_dist_core::offline::make_payload;
use xlqy_launcher_core::error::{fail, kind_of, Kind};
use xlqy_launcher_core::layout::Layout;
use xlqy_launcher_core::ops::{self, Config};
use xlqy_launcher_core::paths::{InstallPaths, LAUNCHER_APP, LAUNCHER_EXE_REL};
use xlqy_launcher_core::progress::Progress;
use xlqy_launcher_core::setup::{install_game_from_payload, run_setup, use_payload};
use xlqy_launcher_core::transport::{DefaultTransport, Transport};
use xlqy_launcher_core::verify::verify_tree;

/// Every request fails as if the origin were unreachable; requests are recorded.
#[derive(Default)]
struct Unreachable {
    urls: Mutex<Vec<String>>,
}

impl Transport for Unreachable {
    fn fetch(&self, url: &str, _: u64, _: &mut dyn FnMut(&[u8]) -> Result<()>) -> Result<u64> {
        self.urls.lock().unwrap().push(url.to_string());
        Err(fail(
            Kind::Network,
            format!("GET {url}: connection refused"),
        ))
    }
}

/// Real `file://` transport that records blob GETs.
#[derive(Default)]
struct Recording {
    inner: DefaultTransport,
    blobs: Mutex<Vec<String>>,
}

impl Transport for Recording {
    fn fetch(
        &self,
        url: &str,
        limit: u64,
        sink: &mut dyn FnMut(&[u8]) -> Result<()>,
    ) -> Result<u64> {
        if url.contains("/v1/blobs/") {
            self.blobs.lock().unwrap().push(url.to_string());
        }
        self.inner.fetch(url, limit, sink)
    }
}

/// A launcher build whose "exe" is a small script (as in selfupdate_flow).
fn launcher_tree(dir: &Path) {
    let exe = dir.join(LAUNCHER_EXE_REL);
    fs::create_dir_all(exe.parent().unwrap()).unwrap();
    fs::write(&exe, "#!/bin/sh\necho launcher\n").unwrap();
}

struct Fixture {
    _dir: tempfile::TempDir,
    work: PathBuf,
    publisher: Publisher,
    game1: Manifest,
    site: PathBuf,
    site_url: String,
}

impl Fixture {
    /// Game build 1 + launcher build 1 published and assembled.
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let work = dir.path().to_path_buf();
        write_tree(&work.join("tree"), 1);
        launcher_tree(&work.join("launcher"));
        let mut publisher = Publisher::new(&work);
        let game1 = publisher.publish(&work.join("tree"), 1, &[]);
        publisher.publish_as(
            Product::Launcher,
            &work.join("launcher"),
            1,
            &[],
            LAUNCHER_EXE_REL,
        );
        let site = work.join("site1");
        let site_url = publisher.assemble(&site);
        Self {
            _dir: dir,
            work,
            publisher,
            game1,
            site,
            site_url,
        }
    }

    /// A fresh payload of the current site (blobs hard-linked to the site).
    fn payload(&self, name: &str) -> PathBuf {
        let out = self.work.join(name);
        make_payload(
            &self.site,
            &out,
            &self.publisher.roots(),
            CHANNEL,
            xlqy_launcher_core::current_platform(),
        )
        .unwrap();
        out
    }

    /// A payload blob the game build needs.
    fn game_blob(&self, payload: &Path) -> PathBuf {
        xlqy_launcher_core::offline::seed_blob_path(payload, &self.game1.blobs[0].sha256)
    }

    fn config(&self, root: &str, bases: Vec<String>, payload: Option<PathBuf>) -> Config {
        let mut cfg = config(&self.work.join(root), bases, self.publisher.roots());
        cfg.payload = payload;
        cfg
    }

    /// Publish game build 2 = build 1 with exactly one file changed.
    fn publish_one_file_change(&mut self) -> (Manifest, String) {
        let tree = self.work.join("tree");
        fs::write(
            tree.join("content/data/version.txt"),
            "v2 — one changed file",
        )
        .unwrap();
        let m = self.publisher.publish(&tree, 2, &[]);
        let site = self.work.join("site2");
        (m, self.publisher.assemble(&site))
    }
}

/// Replace a payload file with different bytes (unlinking first: payload
/// blobs are hard links to the site's).
fn corrupt(path: &Path) {
    let mut bytes = fs::read(path).unwrap();
    let mid = bytes.len() / 2;
    bytes[mid] ^= 0xff;
    fs::remove_file(path).unwrap();
    fs::write(path, bytes).unwrap();
}

fn payload_blobs(payload: &Path) -> Vec<PathBuf> {
    site_blobs(payload)
}

#[test]
fn valid_payload_installs_with_the_network_unreachable() {
    // Arrange
    let f = Fixture::new();
    let payload = f.payload("payload");
    let cfg = f.config(
        "game",
        vec!["https://dl.invalid/".into()],
        Some(payload.clone()),
    );
    let net = Unreachable::default();
    let before: Vec<Vec<u8>> = payload_blobs(&payload)
        .iter()
        .map(|p| fs::read(p).unwrap())
        .collect();

    // Act
    let (_, report) = ops::update(&cfg, &net, &Progress::default()).unwrap();

    // Assert
    let layout = Layout::new(&cfg.root);
    assert_eq!(ops::status(&layout).unwrap().current.unwrap().build_seq, 1);
    assert_eq!(
        net.urls.lock().unwrap().len(),
        0,
        "{:?}",
        net.urls.lock().unwrap()
    );
    assert_eq!(
        (report.blobs_seeded, report.blobs_fetched),
        (f.game1.blobs.len(), 0)
    );
    assert!(verify_tree(&layout.version_dir(1), &f.game1, true, 4, None).is_empty());
    assert!(!layout.blob_cache().exists());
    let after: Vec<Vec<u8>> = payload_blobs(&payload)
        .iter()
        .map(|p| fs::read(p).unwrap())
        .collect();
    assert_eq!(before, after, "the payload must not be modified");
}

#[test]
fn corrupt_payload_blob_is_fetched_from_the_network() {
    // Arrange
    let f = Fixture::new();
    let payload = f.payload("payload");
    corrupt(&f.game_blob(&payload));
    let cfg = f.config("game", vec![f.site_url.clone()], Some(payload));
    let net = Recording::default();

    // Act
    let (_, report) = ops::update(&cfg, &net, &Progress::default()).unwrap();

    // Assert
    let layout = Layout::new(&cfg.root);
    assert_eq!((report.seed_rejected, report.blobs_fetched), (1, 1));
    assert_eq!(report.blobs_seeded, f.game1.blobs.len() - 1);
    assert_eq!(net.blobs.lock().unwrap().len(), 1);
    assert!(verify_tree(&layout.version_dir(1), &f.game1, true, 4, None).is_empty());
}

#[test]
fn corrupt_payload_blob_with_the_network_unreachable_installs_nothing() {
    // Arrange
    let f = Fixture::new();
    let payload = f.payload("payload");
    corrupt(&f.game_blob(&payload));
    let cfg = f.config("game", vec!["https://dl.invalid/".into()], Some(payload));

    // Act
    let result = ops::update(&cfg, &Unreachable::default(), &Progress::default());

    // Assert
    assert_eq!(kind_of(&result.unwrap_err()), Kind::Network);
    let status = ops::status(&Layout::new(&cfg.root)).unwrap();
    assert!(status.current.is_none());
    assert!(status.open_transaction.is_none());
}

#[test]
fn missing_payload_blob_is_fetched_from_the_network() {
    // Arrange
    let f = Fixture::new();
    let payload = f.payload("payload");
    fs::remove_file(&f.game_blob(&payload)).unwrap();
    let cfg = f.config("game", vec![f.site_url.clone()], Some(payload));
    let net = Recording::default();

    // Act
    let (_, report) = ops::update(&cfg, &net, &Progress::default()).unwrap();

    // Assert
    assert_eq!((report.seed_rejected, report.blobs_fetched), (0, 1));
    assert_eq!(report.blobs_seeded, f.game1.blobs.len() - 1);
}

#[test]
fn no_payload_installs_from_the_network_as_before() {
    // Arrange
    let f = Fixture::new();
    let cfg = f.config("game", vec![f.site_url.clone()], None);
    let net = Recording::default();

    // Act
    let (_, report) = ops::update(&cfg, &net, &Progress::default()).unwrap();

    // Assert
    assert_eq!(
        (report.blobs_seeded, report.blobs_fetched),
        (0, f.game1.blobs.len())
    );
    assert_eq!(net.blobs.lock().unwrap().len(), f.game1.blobs.len());
}

#[test]
fn payload_signed_by_an_unknown_root_is_not_trusted() {
    // Arrange: same content, published and signed by a different root.
    let f = Fixture::new();
    let mut other = Publisher::new(&f.work.join("other"));
    other.publish(&f.work.join("tree"), 1, &[]);
    other.publish_as(
        Product::Launcher,
        &f.work.join("launcher"),
        1,
        &[],
        LAUNCHER_EXE_REL,
    );
    other.assemble(&f.work.join("other-site"));
    let foreign = f.work.join("foreign-payload");
    make_payload(
        &f.work.join("other-site"),
        &foreign,
        &other.roots(),
        CHANNEL,
        xlqy_launcher_core::current_platform(),
    )
    .unwrap();
    let cfg = f.config("game", vec!["https://dl.invalid/".into()], Some(foreign));

    // Act
    let result = ops::update(&cfg, &Unreachable::default(), &Progress::default());

    // Assert: nothing installed; the failure is the (unreachable) network fallback.
    assert_eq!(kind_of(&result.unwrap_err()), Kind::Network);
    assert!(ops::status(&Layout::new(&cfg.root))
        .unwrap()
        .current
        .is_none());
}

#[test]
fn tampered_payload_pointer_is_not_trusted() {
    // Arrange
    let f = Fixture::new();
    let payload = f.payload("payload");
    corrupt(&payload.join(format!("v1/channels/{CHANNEL}.xsg")));
    let cfg = f.config("game", vec!["https://dl.invalid/".into()], Some(payload));

    // Act
    let result = ops::update(&cfg, &Unreachable::default(), &Progress::default());

    // Assert
    assert_eq!(kind_of(&result.unwrap_err()), Kind::Network);
    assert!(ops::status(&Layout::new(&cfg.root))
        .unwrap()
        .current
        .is_none());
}

#[test]
fn later_update_downloads_only_the_changed_file() {
    // Arrange
    let mut f = Fixture::new();
    let payload = f.payload("payload");
    let offline = f.config("game", vec!["https://dl.invalid/".into()], Some(payload));
    ops::update(&offline, &Unreachable::default(), &Progress::default()).unwrap();
    let (game2, site2) = f.publish_one_file_change();
    let online = f.config("game", vec![site2], None);
    let net = Recording::default();

    // Act
    let (_, report) = ops::update(&online, &net, &Progress::default()).unwrap();

    // Assert
    let layout = Layout::new(&online.root);
    assert_eq!((report.from, report.to), (Some(1), 2));
    assert_eq!(report.files_written, 1);
    assert_eq!(report.blobs_fetched, 1);
    assert_eq!(net.blobs.lock().unwrap().len(), 1);
    let files = game2
        .entries
        .iter()
        .filter(|e| e.kind == xlqy_dist_core::model::EntryKind::File)
        .count();
    assert_eq!(report.files_reused, files - 1);
    assert!(
        report.bytes_fetched < 1024,
        "fetched {} bytes",
        report.bytes_fetched
    );
    assert!(verify_tree(&layout.version_dir(2), &game2, true, 4, None).is_empty());
}

#[test]
fn payload_older_than_the_accepted_pointer_falls_back_to_the_network() {
    // Arrange: build 2 already installed from the network; the bundle has build 1.
    let mut f = Fixture::new();
    let payload = f.payload("payload");
    let (_, site2) = f.publish_one_file_change();
    ops::update(
        &f.config("game", vec![site2.clone()], None),
        &Recording::default(),
        &Progress::default(),
    )
    .unwrap();
    let cfg = f.config("game", vec![site2], Some(payload));

    // Act
    let (_, report) = ops::update(&cfg, &Recording::default(), &Progress::default()).unwrap();

    // Assert
    assert!(report.up_to_date);
    assert_eq!(
        ops::status(&Layout::new(&cfg.root))
            .unwrap()
            .current
            .unwrap()
            .build_seq,
        2
    );
}

#[test]
fn setup_with_a_payload_installs_launcher_and_game_offline() {
    // Arrange
    let f = Fixture::new();
    let payload = xlqy_launcher_core::offline::open(&f.payload("payload")).unwrap();
    let paths = InstallPaths::under(&f.work.join("home"));
    let mut cfg = f.config("unused", vec!["https://dl.invalid/".into()], None);
    cfg.channel = "stable".into(); // replaced by the payload's channel
    use_payload(&mut cfg, &payload, false);
    let net = Unreachable::default();

    // Act
    let setup = run_setup(&paths, &cfg, None, &net, &Progress::default()).unwrap();
    let (_, game) = install_game_from_payload(&paths, &cfg, &net, &Progress::default()).unwrap();

    // Assert
    assert_eq!(net.urls.lock().unwrap().len(), 0);
    assert_eq!(setup.launcher.build_seq, 1);
    assert!(paths.installed_launcher().exists(), "{}", LAUNCHER_APP);
    assert_eq!((game.to, game.blobs_fetched), (1, 0));
    let s = xlqy_launcher_core::settings::load(&paths.settings_file()).unwrap();
    assert_eq!(s.channel, CHANNEL);
    assert_eq!(s.base_urls, vec!["https://dl.invalid/".to_string()]);
    let layout = Layout::new(paths.game_root());
    assert_eq!(ops::status(&layout).unwrap().current.unwrap().build_seq, 1);
    assert!(verify_tree(&layout.version_dir(1), &f.game1, true, 4, None).is_empty());
}
