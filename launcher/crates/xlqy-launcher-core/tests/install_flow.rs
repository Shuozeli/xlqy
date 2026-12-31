//! Install / update / resume / tamper / mirror / replay behaviour against
//! local `file://` sites built with `xlqy-dist-core`.

mod common;

use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use anyhow::Result;
use common::*;
use xlqy_launcher_core::error::{fail, kind_of, Kind};
use xlqy_launcher_core::layout::Layout;
use xlqy_launcher_core::ops;
use xlqy_launcher_core::progress::Progress;
use xlqy_launcher_core::{xsb, xsf};
use xlqy_launcher_core::transport::{DefaultTransport, Transport};
use xlqy_launcher_core::verify::verify_tree;

/// Counts blob GETs; optionally fails every blob GET after `fail_after`.
struct Recording {
    inner: DefaultTransport,
    blob_gets: Mutex<Vec<String>>,
    fail_after: Option<usize>,
    ok: AtomicUsize,
}

impl Recording {
    fn new(fail_after: Option<usize>) -> Self {
        Self {
            inner: DefaultTransport::new(),
            blob_gets: Mutex::new(Vec::new()),
            fail_after,
            ok: AtomicUsize::new(0),
        }
    }
    fn blob_count(&self) -> usize {
        self.blob_gets.lock().unwrap().len()
    }
}

impl Transport for Recording {
    fn fetch(&self, url: &str, limit: u64, sink: &mut dyn FnMut(&[u8]) -> Result<()>) -> Result<u64> {
        if url.contains("/v1/blobs/") {
            if let Some(n) = self.fail_after {
                if self.ok.load(Ordering::SeqCst) >= n {
                    return Err(fail(Kind::Network, "simulated connection loss"));
                }
            }
            let result = self.inner.fetch(url, limit, sink);
            if result.is_ok() {
                self.ok.fetch_add(1, Ordering::SeqCst);
                self.blob_gets.lock().unwrap().push(url.to_string());
            }
            return result;
        }
        self.inner.fetch(url, limit, sink)
    }
}

#[test]
fn fresh_install_produces_a_verified_current_version() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    write_tree(&dir.path().join("tree"), 1);
    let mut publisher = Publisher::new(dir.path());
    let manifest = publisher.publish(&dir.path().join("tree"), 1, &[]);
    let site = publisher.assemble(&dir.path().join("site"));
    let cfg = config(&dir.path().join("game"), vec![site], publisher.roots());
    let transport = Recording::new(None);

    // Act
    let (_, report) = ops::update(&cfg, &transport, &Progress::default()).unwrap();

    // Assert
    let layout = Layout::new(&cfg.root);
    let status = ops::status(&layout).unwrap();
    assert_eq!(status.current.unwrap().build_seq, 1);
    assert_eq!(report.blobs_fetched, manifest.blobs.len());
    assert!(verify_tree(&layout.version_dir(1), &manifest, true, 4, None).is_empty());
    let map = fs::read(layout.version_dir(1).join("content/data/maps/苗疆竹林.xmap")).unwrap();
    assert_eq!(map, b"map ".repeat(5000));
    assert!(!layout.journal().exists());
    assert!(!layout.blob_cache().exists());
}

#[test]
fn interrupted_download_resumes_without_refetching_finished_blobs() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    write_tree(&dir.path().join("tree"), 1);
    let mut publisher = Publisher::new(dir.path());
    let manifest = publisher.publish(&dir.path().join("tree"), 1, &[]);
    let site = publisher.assemble(&dir.path().join("site"));
    let mut cfg = config(&dir.path().join("game"), vec![site], publisher.roots());
    cfg.download.concurrency = 1;
    let first = Recording::new(Some(2));
    let failed = ops::update(&cfg, &first, &Progress::default());
    let second = Recording::new(None);

    // Act
    let (_, report) = ops::update(&cfg, &second, &Progress::default()).unwrap();

    // Assert
    assert_eq!(kind_of(&failed.unwrap_err()), Kind::Network);
    assert_eq!(first.blob_count(), 2);
    assert_eq!(report.blobs_from_cache, 2);
    assert_eq!(second.blob_count(), manifest.blobs.len() - 2);
    let fetched_twice = second
        .blob_gets
        .lock()
        .unwrap()
        .iter()
        .filter(|u| first.blob_gets.lock().unwrap().contains(u))
        .count();
    assert_eq!(fetched_twice, 0);
}

#[test]
fn tampered_blob_is_rejected_and_current_is_unchanged() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    write_tree(&dir.path().join("v1"), 1);
    write_tree(&dir.path().join("v2"), 2);
    let mut publisher = Publisher::new(dir.path());
    publisher.publish(&dir.path().join("v1"), 1, &[]);
    let site1 = publisher.assemble(&dir.path().join("site1"));
    let cfg1 = config(&dir.path().join("game"), vec![site1], publisher.roots());
    ops::update(&cfg1, &DefaultTransport::new(), &Progress::default()).unwrap();
    let v2 = publisher.publish(&dir.path().join("v2"), 2, &[]);
    let site2_dir = dir.path().join("site2");
    let site2 = publisher.assemble(&site2_dir);
    let new_blob = v2
        .blobs
        .iter()
        .find(|b| !publisher.manifests[0].blobs.contains(b))
        .unwrap();
    let path = site2_dir.join(xlqy_dist_core::store::blob_rel_path(&new_blob.sha256));
    fs::remove_file(&path).unwrap(); // break the hard link into the store
    let mut bytes = fs::read(publisher.store.blob_path(&new_blob.sha256)).unwrap();
    bytes[10] ^= 0xff;
    fs::write(&path, bytes).unwrap();
    let cfg2 = config(&dir.path().join("game"), vec![site2], publisher.roots());

    // Act
    let result = ops::update(&cfg2, &DefaultTransport::new(), &Progress::default());

    // Assert
    assert_eq!(kind_of(&result.unwrap_err()), Kind::Integrity);
    let layout = Layout::new(&cfg2.root);
    let status = ops::status(&layout).unwrap();
    assert_eq!(status.current.unwrap().build_seq, 1);
    assert_eq!(status.open_transaction, None);
    assert!(!layout.version_dir(2).exists());
    assert!(!layout.staging_dir(2).exists());
}

#[test]
fn incremental_update_downloads_only_new_blobs_and_reuses_files() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    write_tree(&dir.path().join("v1"), 1);
    write_tree(&dir.path().join("v2"), 2);
    let mut publisher = Publisher::new(dir.path());
    let v1 = publisher.publish(&dir.path().join("v1"), 1, &[]);
    let site1 = publisher.assemble(&dir.path().join("site1"));
    let game = dir.path().join("game");
    ops::update(&config(&game, vec![site1], publisher.roots()), &DefaultTransport::new(), &Progress::default()).unwrap();
    let v2 = publisher.publish(&dir.path().join("v2"), 2, &[]);
    let site2 = publisher.assemble(&dir.path().join("site2"));
    let transport = Recording::new(None);

    // Act
    let (_, report) = ops::update(&config(&game, vec![site2], publisher.roots()), &transport, &Progress::default()).unwrap();

    // Assert
    let new_blobs: Vec<_> = v2.blobs.iter().filter(|b| !v1.blobs.contains(b)).collect();
    let new_bytes: u64 = new_blobs.iter().map(|b| b.stored_length).sum();
    assert_eq!(report.from, Some(1));
    assert_eq!(transport.blob_count(), new_blobs.len());
    assert!(report.bytes_fetched <= new_bytes);
    assert!(report.files_reused > 40, "reused {}", report.files_reused);
    assert!(report.segments_local > 0, "unchanged chunks of big.bin come from v1");
    let layout = Layout::new(&game);
    let status = ops::status(&layout).unwrap();
    assert_eq!(status.current.unwrap().build_seq, 2);
    assert_eq!(status.previous.unwrap().build_seq, 1);
    assert!(layout.version_dir(1).is_dir(), "previous kept for rollback");
    assert!(verify_tree(&layout.version_dir(2), &v2, true, 4, None).is_empty());
}

#[test]
fn dead_first_mirror_falls_back_to_the_next() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    write_tree(&dir.path().join("tree"), 1);
    let mut publisher = Publisher::new(dir.path());
    let dead = file_url(&dir.path().join("no-such-mirror"));
    let site_dir = dir.path().join("site");
    publisher.publish(&dir.path().join("tree"), 1, &[dead, file_url(&site_dir)]);
    let site = publisher.assemble(&site_dir);
    let cfg = config(&dir.path().join("game"), vec![site], publisher.roots());

    // Act
    let result = ops::update(&cfg, &DefaultTransport::new(), &Progress::default());

    // Assert
    let (release, _) = result.unwrap();
    assert_eq!(release.mirrors.len(), 2);
    assert_eq!(ops::status(&Layout::new(&cfg.root)).unwrap().current.unwrap().build_seq, 1);
}

#[test]
fn replayed_older_channel_pointer_is_rejected() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    write_tree(&dir.path().join("v1"), 1);
    write_tree(&dir.path().join("v2"), 2);
    let mut publisher = Publisher::new(dir.path());
    publisher.publish(&dir.path().join("v1"), 1, &[]);
    let old_site = publisher.assemble(&dir.path().join("site1"));
    publisher.publish(&dir.path().join("v2"), 2, &[]);
    let new_site = publisher.assemble(&dir.path().join("site2"));
    let game = dir.path().join("game");
    ops::check(&config(&game, vec![new_site], publisher.roots()), &DefaultTransport::new(), &Progress::default()).unwrap();

    // Act
    let result = ops::check(&config(&game, vec![old_site], publisher.roots()), &DefaultTransport::new(), &Progress::default());

    // Assert
    let err = result.unwrap_err();
    assert_eq!(kind_of(&err), Kind::Signature);
    assert!(format!("{err:#}").contains("rollback"));
}

#[test]
fn site_signed_by_unknown_root_is_rejected() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    write_tree(&dir.path().join("tree"), 1);
    let mut publisher = Publisher::new(dir.path());
    publisher.publish(&dir.path().join("tree"), 1, &[]);
    let site = publisher.assemble(&dir.path().join("site"));
    let stranger = Publisher::new(&dir.path().join("other"));

    // Act
    let result = ops::update(&config(&dir.path().join("game"), vec![site], stranger.roots()), &DefaultTransport::new(), &Progress::default());

    // Assert
    assert_eq!(kind_of(&result.unwrap_err()), Kind::RootMismatch);
    assert!(!dir.path().join("game/versions").exists());
}

#[test]
fn install_converts_sheets_to_xsf_and_still_verifies() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    write_tree_with_big_sheet(&dir.path().join("tree"));
    let mut publisher = Publisher::new(dir.path());
    let manifest = publisher.publish(&dir.path().join("tree"), 1, &[]);
    let site = publisher.assemble(&dir.path().join("site"));
    let cfg = config(&dir.path().join("game"), vec![site], publisher.roots());

    // Act
    ops::update(&cfg, &DefaultTransport::new(), &Progress::default()).unwrap();

    // Assert
    let version = Layout::new(&cfg.root).version_dir(1);
    let list = fs::read_to_string(xsf::index_path(&version)).unwrap();
    assert_eq!(list, format!("{}\nenemies/sheets/abc1.png\n", xsf::INDEX_HEADER));
    assert!(version.join("content/assets/xsf/enemies/sheets/abc1.xsp").is_file());
    let maps = fs::read_to_string(xsf::maps_index_path(&version)).unwrap();
    assert_eq!(maps, format!("{}\ntiles/七星洞\n", xsf::MAPS_INDEX_HEADER));
    assert!(version.join("content/assets/xsm/tiles/七星洞.xmp").is_file());
    assert!(verify_tree(&version, &manifest, false, 4, None).is_empty(), "quick verify");
    assert!(verify_tree(&version, &manifest, true, 4, None).is_empty(), "full verify");
}

#[test]
fn repair_restores_only_missing_map_packs() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    write_tree_with_big_sheet(&dir.path().join("tree"));
    let mut publisher = Publisher::new(dir.path());
    publisher.publish(&dir.path().join("tree"), 1, &[]);
    let site = publisher.assemble(&dir.path().join("site"));
    let cfg = config(&dir.path().join("game"), vec![site], publisher.roots());
    ops::update(&cfg, &DefaultTransport::new(), &Progress::default()).unwrap();
    let version = Layout::new(&cfg.root).version_dir(1);
    let sprite_pack = version.join("content/assets/xsf/enemies/sheets/abc1.xsp");
    let made = fs::metadata(&sprite_pack).unwrap().modified().unwrap();
    fs::remove_dir_all(version.join("content/assets/xsm")).unwrap();

    // Act
    let report = ops::verify(&cfg, Some(&DefaultTransport::new()), &Progress::default()).unwrap();

    // Assert
    assert!(report.bad.is_empty());
    assert!(xsf::maps_index_path(&version).is_file());
    assert!(version.join("content/assets/xsm/tiles/七星洞.xmp").is_file());
    assert_eq!(fs::metadata(&sprite_pack).unwrap().modified().unwrap(), made, "the sprite step reran");
}

#[test]
fn repair_restores_missing_xsf_and_removes_a_legacy_split() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    write_tree_with_big_sheet(&dir.path().join("tree"));
    let mut publisher = Publisher::new(dir.path());
    publisher.publish(&dir.path().join("tree"), 1, &[]);
    let site = publisher.assemble(&dir.path().join("site"));
    let cfg = config(&dir.path().join("game"), vec![site], publisher.roots());
    ops::update(&cfg, &DefaultTransport::new(), &Progress::default()).unwrap();
    let version = Layout::new(&cfg.root).version_dir(1);
    fs::remove_dir_all(version.join("content/assets/xsf")).unwrap();
    fs::remove_dir_all(version.join("content/assets/xsm")).unwrap();
    let legacy = version.join("content/assets/split/enemies/abc1");
    fs::create_dir_all(&legacy).unwrap();
    fs::write(legacy.join("0_0.png"), b"old").unwrap();

    // Act
    let report = ops::verify(&cfg, Some(&DefaultTransport::new()), &Progress::default()).unwrap();

    // Assert
    assert!(report.bad.is_empty());
    assert!(xsf::index_path(&version).is_file());
    assert!(version.join("content/assets/xsf/enemies/sheets/abc1.xsp").is_file());
    assert!(xsf::maps_index_path(&version).is_file());
    assert!(version.join("content/assets/xsm/tiles/七星洞.xmp").is_file());
    assert!(!version.join("content/assets/split").exists());
}

/// `write_tree` plus a skill icon and a small HUD image (XSB members).
fn write_tree_with_small_images(root: &std::path::Path) {
    write_tree(root, 1);
    fs::create_dir_all(root.join("content/assets/skills")).unwrap();
    fs::create_dir_all(root.join("content/assets/ui/game-hud")).unwrap();
    fs::write(root.join("content/assets/skills/fire_icon.png"), noise(900, 7)).unwrap();
    fs::write(root.join("content/assets/ui/game-hud/bar.png"), noise(1200, 8)).unwrap();
}

/// The members of `<version>/content/assets/xsb/<name>` as owned pairs.
fn pack_members(version: &std::path::Path, name: &str) -> Vec<(String, Vec<u8>)> {
    let bytes = fs::read(version.join("content").join(xsb::XSB_DIR).join(name)).unwrap();
    xsb::decode_pack(&bytes).unwrap().into_iter().map(|(p, b)| (p, b.to_vec())).collect()
}

#[test]
fn install_packs_small_images_and_still_verifies() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    write_tree_with_small_images(&dir.path().join("tree"));
    let mut publisher = Publisher::new(dir.path());
    let manifest = publisher.publish(&dir.path().join("tree"), 1, &[]);
    let site = publisher.assemble(&dir.path().join("site"));
    let cfg = config(&dir.path().join("game"), vec![site], publisher.roots());

    // Act
    ops::update(&cfg, &DefaultTransport::new(), &Progress::default()).unwrap();

    // Assert
    let version = Layout::new(&cfg.root).version_dir(1);
    let list = fs::read_to_string(xsb::index_path(&version)).unwrap();
    assert!(list.starts_with(&format!("{}\n", xsb::INDEX_HEADER)));
    assert!(list.contains("pack skill-icons.xsb\nskills/fire_icon.png\n"));
    assert!(list.contains("pack ui-game-hud.xsb\nui/game-hud/bar.png\n"));
    assert!(!list.contains("ui/a.png"), "large files stay loose");
    assert_eq!(pack_members(&version, "skill-icons.xsb"), vec![("skills/fire_icon.png".to_string(), noise(900, 7))]);
    assert!(verify_tree(&version, &manifest, true, 4, None).is_empty(), "full verify");
}

#[test]
fn repair_rebuilds_the_packs_from_the_repaired_files() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    write_tree_with_small_images(&dir.path().join("tree"));
    let mut publisher = Publisher::new(dir.path());
    publisher.publish(&dir.path().join("tree"), 1, &[]);
    let site = publisher.assemble(&dir.path().join("site"));
    let cfg = config(&dir.path().join("game"), vec![site], publisher.roots());
    ops::update(&cfg, &DefaultTransport::new(), &Progress::default()).unwrap();
    let version = Layout::new(&cfg.root).version_dir(1);
    let member = version.join("content/assets/ui/game-hud/bar.png");
    let pack = version.join("content").join(xsb::XSB_DIR).join("ui-game-hud.xsb");
    for file in [&member, &pack] {
        let mut permissions = fs::metadata(file).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(false);
        fs::set_permissions(file, permissions).unwrap();
    }
    fs::write(&member, b"corrupt").unwrap();
    fs::write(&pack, b"corrupt").unwrap();

    // Act
    let report = ops::verify(&cfg, Some(&DefaultTransport::new()), &Progress::default()).unwrap();

    // Assert
    assert_eq!(report.bad.len(), 1);
    let members = pack_members(&version, "ui-game-hud.xsb");
    assert_eq!(members, vec![("ui/game-hud/bar.png".to_string(), noise(1200, 8))]);
}

#[test]
fn repair_finds_a_damaged_byte_in_every_kind_of_pack() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let tree = dir.path().join("tree");
    write_tree_with_big_sheet(&tree);
    fs::create_dir_all(tree.join("content/assets/ui/game-hud")).unwrap();
    fs::write(tree.join("content/assets/ui/game-hud/bar.png"), noise(1200, 8)).unwrap();
    let mut publisher = Publisher::new(dir.path());
    publisher.publish(&tree, 1, &[]);
    let site = publisher.assemble(&dir.path().join("site"));
    let cfg = config(&dir.path().join("game"), vec![site], publisher.roots());
    ops::update(&cfg, &DefaultTransport::new(), &Progress::default()).unwrap();
    let version = Layout::new(&cfg.root).version_dir(1);
    let packs = ["xsf/enemies/sheets/abc1.xsp", "xsm/tiles/七星洞.xmp", "xsb/ui-game-hud.xsb"]
        .map(|pack| version.join("content/assets").join(pack));
    let good = packs.each_ref().map(|pack| fs::read(pack).unwrap());
    for pack in &packs {
        let mut bytes = fs::read(pack).unwrap();
        *bytes.last_mut().unwrap() ^= 1;
        fs::write(pack, bytes).unwrap();
    }

    // Act
    let report = ops::verify(&cfg, Some(&DefaultTransport::new()), &Progress::default()).unwrap();

    // Assert
    assert!(report.bad.is_empty());
    assert!(packs.each_ref().map(|pack| fs::read(pack).unwrap()) == good);
}

#[test]
fn repair_makes_one_missing_pack_again() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    write_tree_with_small_images(&dir.path().join("tree"));
    let mut publisher = Publisher::new(dir.path());
    publisher.publish(&dir.path().join("tree"), 1, &[]);
    let site = publisher.assemble(&dir.path().join("site"));
    let cfg = config(&dir.path().join("game"), vec![site], publisher.roots());
    ops::update(&cfg, &DefaultTransport::new(), &Progress::default()).unwrap();
    let version = Layout::new(&cfg.root).version_dir(1);
    fs::remove_file(version.join("content").join(xsb::XSB_DIR).join("skill-icons.xsb")).unwrap();

    // Act
    let report = ops::verify(&cfg, Some(&DefaultTransport::new()), &Progress::default()).unwrap();

    // Assert
    assert!(report.bad.is_empty());
    assert_eq!(pack_members(&version, "skill-icons.xsb").len(), 1);
}

#[test]
fn repair_restores_missing_packs() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    write_tree_with_small_images(&dir.path().join("tree"));
    let mut publisher = Publisher::new(dir.path());
    publisher.publish(&dir.path().join("tree"), 1, &[]);
    let site = publisher.assemble(&dir.path().join("site"));
    let cfg = config(&dir.path().join("game"), vec![site], publisher.roots());
    ops::update(&cfg, &DefaultTransport::new(), &Progress::default()).unwrap();
    let version = Layout::new(&cfg.root).version_dir(1);
    fs::remove_dir_all(version.join("content").join(xsb::XSB_DIR)).unwrap();

    // Act
    let report = ops::verify(&cfg, Some(&DefaultTransport::new()), &Progress::default()).unwrap();

    // Assert
    assert!(report.bad.is_empty());
    assert!(xsb::index_path(&version).is_file());
    assert_eq!(pack_members(&version, "skill-icons.xsb").len(), 1);
}
