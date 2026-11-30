//! Crash recovery states, verify & repair and launch (running-game rules:
//! `multi_window.rs`).
//! (Real process kills at each crash point are exercised by the scripted
//! E2E through `XLQY_LAUNCHER_FAULT`; here the on-disk states are built
//! directly.)

mod common;

use std::fs;

use common::*;
use xlqy_launcher_core::error::{kind_of, Kind};
use xlqy_launcher_core::journal::{self, Journal};
use xlqy_launcher_core::launch::{launch, LaunchOptions};
use xlqy_launcher_core::layout::Layout;
use xlqy_launcher_core::ops;
use xlqy_launcher_core::progress::Progress;
use xlqy_launcher_core::recovery::{recover, Recovered};
use xlqy_launcher_core::transport::{DefaultTransport, Transport};

struct Fixture {
    _dir: tempfile::TempDir,
    publisher: Publisher,
    root: std::path::PathBuf,
    base: std::path::PathBuf,
    sites: usize,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().to_path_buf();
        Self {
            publisher: Publisher::new(&base),
            root: base.join("game"),
            base,
            _dir: dir,
            sites: 0,
        }
    }
    /// Publish variant `seq` and install it.
    fn ship(&mut self, seq: u64) -> xlqy_dist_core::model::Manifest {
        let tree = self.base.join(format!("tree{seq}"));
        write_tree(&tree, seq);
        let m = self.publisher.publish(&tree, seq, &[]);
        self.sites += 1;
        let site = self.publisher.assemble(&self.base.join(format!("site{}", self.sites)));
        let cfg = config(&self.root, vec![site], self.publisher.roots());
        ops::update(&cfg, &DefaultTransport::new() as &dyn Transport, &Progress::default()).unwrap();
        m
    }
    fn layout(&self) -> Layout {
        Layout::new(&self.root)
    }
}

#[test]
fn uncommitted_transaction_is_rolled_back_on_next_start() {
    // Arrange: crash after `rename(staging, versions/2)`, before the commit.
    let mut fx = Fixture::new();
    fx.ship(1);
    let layout = fx.layout();
    journal::begin(&layout.journal(), &Journal { build_seq: 2, manifest_sha256: [7; 32] }).unwrap();
    fs::create_dir_all(layout.version_dir(2).join("app")).unwrap();
    fs::create_dir_all(layout.staging_dir(2)).unwrap();
    fs::create_dir_all(layout.blob_cache()).unwrap();
    fs::write(layout.blob_cache().join("ab.part"), b"partial").unwrap();
    fs::write(layout.blob_cache().join("cd.xblob"), b"finished").unwrap();

    // Act
    let recovered = recover(&layout).unwrap();

    // Assert
    assert_eq!(recovered, Recovered::RolledBack(2));
    assert!(!layout.version_dir(2).exists());
    assert!(!layout.staging_dir(2).exists());
    assert!(!layout.journal().exists());
    assert!(!layout.blob_cache().join("ab.part").exists());
    assert!(layout.blob_cache().join("cd.xblob").exists(), "finished blobs kept for resume");
    assert_eq!(ops::status(&layout).unwrap().current.unwrap().build_seq, 1);
}

#[test]
fn committed_transaction_with_leftover_journal_is_finished() {
    // Arrange: crash after the state commit, before the journal was cleared.
    let mut fx = Fixture::new();
    fx.ship(1);
    fx.ship(2);
    fx.ship(3);
    let layout = fx.layout();
    let current = ops::status(&layout).unwrap().current.unwrap();
    journal::begin(&layout.journal(), &Journal { build_seq: 3, manifest_sha256: current.manifest_sha256 }).unwrap();
    fs::create_dir_all(layout.version_dir(1)).unwrap(); // not yet cleaned up

    // Act
    let recovered = recover(&layout).unwrap();

    // Assert
    assert_eq!(recovered, Recovered::FinishedCommitted(3));
    assert!(!layout.journal().exists());
    assert!(!layout.version_dir(1).exists());
    assert!(layout.version_dir(2).is_dir() && layout.version_dir(3).is_dir());
}

#[test]
fn verify_finds_damage_and_repair_restores_the_tree() {
    // Arrange
    let mut fx = Fixture::new();
    fx.ship(1);
    let layout = fx.layout();
    let dir = layout.version_dir(1);
    let victim = dir.join("content/assets/ui/sprite07.png");
    xlqy_launcher_core::fsutil::remove_file(&victim).unwrap();
    fs::write(&victim, b"corrupted by antivirus").unwrap();
    xlqy_launcher_core::fsutil::remove_file(&dir.join("content/data/version.txt")).unwrap();
    let site = common::file_url(&fx.base.join("site1"));
    let cfg = config(&fx.root, vec![site], fx.publisher.roots());

    // Act
    let found = ops::verify(&cfg, None, &Progress::default()).unwrap();
    let repaired = ops::verify(&cfg, Some(&DefaultTransport::new()), &Progress::default()).unwrap();
    let after = ops::verify(&cfg, None, &Progress::default()).unwrap();

    // Assert
    assert_eq!(found.bad.len(), 2);
    assert_eq!(repaired.repaired, 2);
    assert!(after.bad.is_empty());
    assert_eq!(fs::read(dir.join("content/data/version.txt")).unwrap(), b"v1");
}

#[test]
fn launch_without_install_is_not_installed() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();

    // Act
    let result = launch(&Layout::new(dir.path()), &LaunchOptions::default());

    // Assert
    assert_eq!(kind_of(&result.unwrap_err()), Kind::NotInstalled);
}

#[test]
fn offline_launch_passes_external_content_dir() {
    // Arrange: sites deleted = offline; launch must not need the network.
    let mut fx = Fixture::new();
    fx.ship(1);
    fs::remove_dir_all(fx.base.join("site1")).unwrap();
    let out = fx.base.join("game-args.txt");
    std::env::set_var("XLQY_TEST_OUT", &out);
    let opts = LaunchOptions { extra_args: vec!["--extra".into()], wait: true };

    // Act
    let launched = launch(&fx.layout(), &opts).unwrap();

    // Assert
    let content = fx.layout().version_dir(1).join("content");
    let text = fs::read_to_string(&out).unwrap();
    let args = text.lines().take_while(|l| !l.starts_with("env=")).collect::<Vec<_>>().join(" ");
    assert_eq!(launched.exit_code, Some(0));
    let flag = format!("--xlqy-content={}", content.display());
    assert_eq!(args.replace('"', "").trim(), format!("--from-manifest {flag} --extra"));
    assert!(text.contains(&format!("env={}", content.display())));
    assert!(!fx.layout().running_file().exists());
}
