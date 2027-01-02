use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use ed25519_dalek::SigningKey;
use xlqy_dist_core::build::{build, BuildSpec};
use xlqy_dist_core::envelope::TrustedKeys;
use xlqy_dist_core::keys::generate_signing_key;
use xlqy_dist_core::manifest_codec::encode_manifest;
use xlqy_dist_core::model::{Manifest, PackParams, Platform, Product};
use xlqy_dist_core::prior::PriorIndex;
use xlqy_dist_core::release::{
    sign_manifest, update_channel, write_keyset, ChannelSet, ChannelUpdate,
};
use xlqy_dist_core::scan::{scan, InputMapping, ScanOptions};
use xlqy_dist_core::site::assemble;
use xlqy_dist_core::store::Store;
use xlqy_launcher_core::download::DownloadOptions;
use xlqy_launcher_core::ops::Config;
use xlqy_launcher_core::remote::RetryPolicy;
use xlqy_launcher_core::transport::DefaultTransport;

use super::boot_record::BootRecord;
use super::config::{ApkInfo, CHANNEL};
use super::worker::{plan, run_with, Phase, Plan, Shared};

// ── Boot record ─────────────────────────────────────────────────────────

#[test]
fn the_boot_record_round_trips_through_godot_config_text() {
    // Arrange
    let record = BootRecord {
        seq: 12,
        fallback: 11,
        bad: vec![9, 13],
        attempts: 1,
    };

    // Act
    let parsed = BootRecord::parse(&record.encode());

    // Assert
    assert_eq!(parsed, record);
    assert!(record.encode().starts_with("[logic]\nseq=12\n"));
}

#[test]
fn a_malformed_boot_record_means_the_apk_logic() {
    // Arrange
    let text = "garbage\nseq=abc\nbad=[x, 4]\n";

    // Act
    let record = BootRecord::parse(text);

    // Assert
    assert_eq!(record.seq, 0);
    assert_eq!(record.bad, vec![4]);
}

#[test]
fn activating_a_version_keeps_the_previous_good_one_as_fallback() {
    // Arrange
    let mut record = BootRecord {
        seq: 5,
        attempts: 1,
        ..BootRecord::default()
    };

    // Act
    record.activate(6);

    // Assert
    assert_eq!((record.seq, record.fallback, record.attempts), (6, 5, 0));
}

#[test]
fn a_bad_version_never_becomes_the_fallback() {
    // Arrange
    let mut record = BootRecord {
        seq: 5,
        fallback: 3,
        bad: vec![5],
        attempts: 0,
    };

    // Act
    record.activate(6);

    // Assert
    assert_eq!((record.seq, record.fallback), (6, 3));
}

#[test]
fn reaching_the_login_screen_clears_the_boot_attempts() {
    // Arrange
    let mut record = BootRecord {
        seq: 5,
        attempts: 1,
        ..BootRecord::default()
    };

    // Act
    let changed = record.boot_ok();

    // Assert
    assert!(changed);
    assert_eq!(record.attempts, 0);
}

#[test]
fn record_updates_apply_on_top_of_the_saved_record() {
    // Arrange
    let dir = std::env::temp_dir().join(format!("xlqy-boot-record-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    BootRecord {
        seq: 0,
        attempts: 1,
        ..BootRecord::default()
    }
    .save(&dir)
    .unwrap();
    BootRecord::update(&dir, |record| record.activate(2)).unwrap();

    // Act
    BootRecord::update(&dir, |record| record.boot_ok()).unwrap();

    // Assert
    let saved = BootRecord::load(&dir);
    let _ = fs::remove_dir_all(&dir);
    assert_eq!((saved.seq, saved.attempts), (2, 0));
}

// ── APK facts and the update decision ───────────────────────────────────

#[test]
fn the_apk_config_names_its_shell_and_logic_builds() {
    // Arrange
    let cfg = "release=xlqy@0.8.30+abc\nws_url=wss://example.com/ws\nshell=2\nlogic_seq=7\n";

    // Act
    let info = ApkInfo::parse(cfg);

    // Assert
    assert_eq!(
        info,
        ApkInfo {
            shell: 2,
            logic_seq: 7
        }
    );
}

#[test]
fn the_update_decision_skips_older_and_bad_versions() {
    // Arrange
    let record = BootRecord {
        bad: vec![9],
        ..BootRecord::default()
    };

    // Act
    let decisions = [
        plan(8, 8, None, &record),
        plan(8, 7, None, &record),
        plan(8, 9, None, &record),
        plan(8, 10, Some(10), &record),
        plan(8, 10, Some(8), &record),
    ];

    // Assert
    assert_eq!(
        decisions,
        [
            Plan::UpToDate,
            Plan::UpToDate,
            Plan::RolledBack,
            Plan::Activate(10),
            Plan::Install(10),
        ]
    );
}

// ── Installing from a signed local site ─────────────────────────────────

const PLATFORM: Platform = Platform::AndroidX86_64;

struct Site {
    dir: PathBuf,
    store: Store,
    release: SigningKey,
    root: SigningKey,
    manifests: Vec<Manifest>,
}

impl Site {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "xlqy-logic-update-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        fs::create_dir_all(&dir).unwrap();
        Self {
            store: Store::open(&dir.join("store")).unwrap(),
            release: generate_signing_key().unwrap(),
            root: generate_signing_key().unwrap(),
            manifests: Vec::new(),
            dir,
        }
    }

    /// A logic bundle: the library, the scripts pack and its GDExtension file.
    fn bundle(&self, seq: u64) -> PathBuf {
        let tree = self.dir.join(format!("tree-{seq}"));
        fs::create_dir_all(&tree).unwrap();
        fs::write(
            tree.join("libxlqy_godot.so"),
            format!("library {seq}").repeat(64),
        )
        .unwrap();
        fs::write(tree.join("logic.zip"), format!("scripts {seq}")).unwrap();
        fs::write(tree.join("xlqy.gdextension"), "[configuration]\n").unwrap();
        tree
    }

    fn publish(&mut self, seq: u64, min_shell: u64) {
        let tree = self.bundle(seq);
        let inputs = [InputMapping::parse(&format!("={}", tree.display())).unwrap()];
        let items = scan(&inputs, &ScanOptions::default()).unwrap();
        let prior = PriorIndex::from_manifests(&self.manifests, &self.store).unwrap();
        let spec = BuildSpec {
            product: Product::Game,
            platform: PLATFORM,
            version: format!("0.8.{seq}"),
            build_seq: seq,
            source_commit: None,
            protocol_tag: vec![],
            save_schema_version: 1,
            min_launcher_build_seq: min_shell,
            launch: None,
            created_unix: 1_700_000_000,
            params: PackParams::default(),
        };
        let (manifest, _) = build(&items, &spec, &prior, &self.store).unwrap();
        let pending = self
            .store
            .pending_path(manifest.product, manifest.platform, seq);
        fs::write(&pending, encode_manifest(&manifest)).unwrap();
        if !self.store.keyset_path().exists() {
            write_keyset(
                &self.store,
                &[&self.root],
                &[self.release.verifying_key()],
                1,
                1,
            )
            .unwrap();
        }
        sign_manifest(&self.store, &pending, &self.release).unwrap();
        let sets = [ChannelSet {
            product: Product::Game,
            platform: PLATFORM,
            build_seq: seq,
        }];
        let update = ChannelUpdate {
            name: CHANNEL,
            sets: &sets,
            base_urls: &[],
            backup_base_urls: &[],
            clear_backup_base_urls: false,
            issued_unix: 1,
            expires_unix: 0,
            allow_downgrade: false,
        };
        update_channel(&self.store, &self.release, &update).unwrap();
        self.manifests.push(manifest);
    }

    /// Assemble the site and the launcher config of a phone with `shell`.
    fn config(&self, shell: u64) -> Config {
        let site = self.dir.join("site");
        let _ = fs::remove_dir_all(&site);
        assemble(&self.store, &site, 10).unwrap();
        std::env::set_var(
            xlqy_launcher_core::logfile::ENV,
            self.dir.join("logs").display().to_string(),
        );
        Config {
            root: self.logic_root(),
            base_urls: vec![format!("file://{}/", site.display())],
            backup_urls: Vec::new(),
            channel: CHANNEL.into(),
            product: Product::Game,
            platform: PLATFORM,
            download: DownloadOptions {
                attempts_per_mirror: 1,
                backoff_base: Duration::from_millis(1),
                backoff_max: Duration::from_millis(2),
                region: xlqy_launcher_core::region::RegionPolicy::Fixed(
                    xlqy_launcher_core::region::Region::Abroad,
                ),
                ..DownloadOptions::default()
            },
            fetch: RetryPolicy {
                attempts: 1,
                backoff_base: Duration::from_millis(1),
                backoff_max: Duration::from_millis(2),
                primary_rounds: 1,
            },
            threads: 2,
            roots: TrustedKeys {
                keys: vec![self.root.verifying_key()],
                threshold: 1,
            },
            launcher_build_seq: shell,
            payload: None,
        }
    }

    fn logic_root(&self) -> PathBuf {
        self.dir.join("files").join("logic")
    }
}

impl Drop for Site {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn run(cfg: &Config, running: u64) -> (Phase, String) {
    let shared = Shared::new();
    shared.finish(run_with(&shared, cfg, &DefaultTransport::new(), running));
    let view = shared.snapshot();
    (view.phase, view.error)
}

fn read(root: &Path, seq: u64, file: &str) -> String {
    fs::read_to_string(root.join("versions").join(seq.to_string()).join(file)).unwrap()
}

#[test]
fn a_newer_bundle_is_installed_and_activated_for_the_next_start() {
    // Arrange
    let mut site = Site::new("install");
    site.publish(2, 1);
    let cfg = site.config(1);

    // Act
    let (phase, error) = run(&cfg, 1);

    // Assert
    assert_eq!(phase, Phase::Ready, "{error}");
    assert_eq!(read(&cfg.root, 2, "logic.zip"), "scripts 2");
    assert!(read(&cfg.root, 2, "libxlqy_godot.so").starts_with("library 2"));
    assert_eq!(BootRecord::load(&cfg.root).seq, 2);
}

#[test]
fn the_running_version_is_not_installed_again() {
    // Arrange
    let mut site = Site::new("latest");
    site.publish(2, 1);
    let cfg = site.config(1);

    // Act
    let (phase, _) = run(&cfg, 2);

    // Assert
    assert_eq!(phase, Phase::Latest);
    assert!(!cfg.root.join("versions").join("2").exists());
}

#[test]
fn a_version_that_failed_to_boot_is_never_installed_again() {
    // Arrange
    let mut site = Site::new("bad");
    site.publish(3, 1);
    let cfg = site.config(1);
    BootRecord {
        seq: 0,
        fallback: 0,
        bad: vec![3],
        attempts: 0,
    }
    .save(&cfg.root)
    .unwrap();

    // Act
    let (phase, _) = run(&cfg, 2);

    // Assert
    assert_eq!(phase, Phase::RolledBack);
    assert_eq!(BootRecord::load(&cfg.root).seq, 0);
}

#[test]
fn a_bundle_for_a_newer_apk_asks_for_the_new_apk() {
    // Arrange
    let mut site = Site::new("shell");
    site.publish(4, 2);
    let cfg = site.config(1);

    // Act
    let (phase, _) = run(&cfg, 1);

    // Assert
    assert_eq!(phase, Phase::ApkTooOld);
    assert_eq!(BootRecord::load(&cfg.root).seq, 0);
}

#[test]
fn an_unreachable_mirror_leaves_the_running_logic_in_place() {
    // Arrange
    let mut site = Site::new("offline");
    site.publish(2, 1);
    let mut cfg = site.config(1);
    cfg.base_urls = vec![format!("file://{}/missing/", site.dir.display())];

    // Act
    let (phase, error) = run(&cfg, 1);

    // Assert
    assert_eq!(phase, Phase::Failed);
    assert!(!error.is_empty());
    assert_eq!(BootRecord::load(&cfg.root).seq, 0);
}

#[test]
fn a_site_signed_by_another_root_is_refused() {
    // Arrange
    let mut site = Site::new("roots");
    site.publish(2, 1);
    let mut cfg = site.config(1);
    cfg.roots = TrustedKeys {
        keys: vec![generate_signing_key().unwrap().verifying_key()],
        threshold: 1,
    };

    // Act
    let (phase, _) = run(&cfg, 1);

    // Assert
    assert_eq!(phase, Phase::Failed);
    assert!(!cfg.root.join("versions").join("2").exists());
}

#[test]
fn an_install_keeps_the_running_version_after_a_rollback() {
    // Arrange: 2 ran fine, 3 was installed and failed, Boot fell back to 2.
    // The installer still has 3 as current and 2 as previous.
    let mut site = Site::new("keep");
    site.publish(2, 1);
    let cfg = site.config(1);
    run(&cfg, 1);
    site.publish(3, 1);
    let cfg = site.config(1);
    run(&cfg, 2);
    BootRecord {
        seq: 2,
        fallback: 0,
        bad: vec![3],
        attempts: 0,
    }
    .save(&cfg.root)
    .unwrap();
    site.publish(4, 1);
    let cfg = site.config(1);

    // Act
    let (phase, error) = run(&cfg, 2);

    // Assert
    assert_eq!(phase, Phase::Ready, "{error}");
    assert!(cfg
        .root
        .join("versions")
        .join("2")
        .join("libxlqy_godot.so")
        .exists());
    let record = BootRecord::load(&cfg.root);
    assert_eq!((record.seq, record.fallback), (4, 2));
}

#[path = "retry_tests.rs"]
mod retry_tests;
