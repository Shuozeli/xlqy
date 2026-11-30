//! Game updates on links that keep breaking long transfers (「游戏更新频繁
//! 失败」, players in mainland China on Cloudflare Pages, which ignores
//! `Range`, so every broken transfer starts over at byte 0).
//!
//! Regressions for:
//! * a blob whose transfers kept breaking off mid-body failed the whole
//!   update after `attempts_per_mirror` attempts although each attempt was
//!   delivering data;
//! * a blob that failed its whole retry ladder failed the update at once
//!   (no later round once the link came back);
//! * the ≈ 5 MB game manifest was fetched in memory with the small-file
//!   policy (4 attempts, no resume), the weakest step of a small update.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::slow_http::{Behaviour, SlowServer};
use common::{config, noise, Publisher};
use xlqy_dist_core::model::PackParams;
use xlqy_launcher_core::ops;
use xlqy_launcher_core::progress::Progress;
use xlqy_launcher_core::transport::DefaultTransport;

/// A small game tree: six 300 KB incompressible files (~one blob each).
fn tree(root: &Path) {
    fs::create_dir_all(root.join("app/bin")).unwrap();
    fs::create_dir_all(root.join("content/assets")).unwrap();
    fs::write(root.join(common::GAME), "#!/bin/sh\nexit 0\n").unwrap();
    for i in 0..6u64 {
        fs::write(root.join(format!("content/assets/p{i}.bin")), noise(300_000, 40 + i)).unwrap();
    }
}

/// Publish one build and return (site dir, the largest blob's site path).
fn site(dir: &Path) -> (PathBuf, String, u64, Publisher) {
    let mut publisher = Publisher::new(dir);
    publisher.params = PackParams { blob_target_decoded: 256 * 1024, ..PackParams::default() };
    tree(&dir.join("tree"));
    publisher.publish(&dir.join("tree"), 1, &[]);
    let site = dir.join("site");
    publisher.assemble(&site);
    let blob = common::site_blobs(&site)
        .into_iter()
        .max_by_key(|p| fs::metadata(p).unwrap().len())
        .unwrap();
    let len = fs::metadata(&blob).unwrap().len();
    let rel = blob.strip_prefix(&site).unwrap().to_string_lossy().replace('\\', "/");
    (site, rel, len, publisher)
}

fn manifest_rel(site: &Path) -> (String, u64) {
    let file = fs::read_dir(site.join("v1/manifests")).unwrap().flatten().next().unwrap().path();
    let len = fs::metadata(&file).unwrap().len();
    (format!("v1/manifests/{}", file.file_name().unwrap().to_string_lossy()), len)
}

#[test]
fn a_blob_whose_transfers_keep_breaking_mid_body_still_installs() {
    // Arrange: the first 12 GETs of the largest blob break off at 2/3 of
    // the body (no Range, like Pages): more broken attempts than the
    // per-mirror budget, but every one of them delivered data.
    let dir = tempfile::tempdir().unwrap();
    let (site, blob, len, publisher) = site(dir.path());
    let server = SlowServer::start(
        &site,
        Behaviour { drop_prefix: Some((blob.clone(), 12, len * 2 / 3)), ..Behaviour::default() },
    );
    let mut cfg = config(&dir.path().join("game"), vec![server.base.clone()], publisher.roots());
    cfg.download.attempts_per_mirror = 8;

    // Act
    let result = ops::update(&cfg, &DefaultTransport::new(), &Progress::default());

    // Assert
    let (_, report) = result.unwrap();
    assert_eq!(report.to, 1);
    assert!(server.prefix_hits() > 12, "the blob must have been retried past the broken attempts");
    assert!(ops::verify(&cfg, None, &Progress::default()).unwrap().bad.is_empty());
}

#[test]
fn a_blob_that_failed_its_whole_retry_ladder_gets_a_later_round() {
    // Arrange: the largest blob's first 10 GETs return no body at all (a
    // short outage for that file), more than one ladder of 8 attempts.
    let dir = tempfile::tempdir().unwrap();
    let (site, blob, _, publisher) = site(dir.path());
    let server = SlowServer::start(
        &site,
        Behaviour { drop_prefix: Some((blob.clone(), 10, 0)), ..Behaviour::default() },
    );
    let mut cfg = config(&dir.path().join("game"), vec![server.base.clone()], publisher.roots());
    cfg.download.attempts_per_mirror = 8;

    // Act
    let result = ops::update(&cfg, &DefaultTransport::new(), &Progress::default());

    // Assert
    let (_, report) = result.unwrap();
    assert_eq!(report.to, 1);
    assert_eq!(server.prefix_hits(), 11);
}

#[test]
fn a_blob_that_never_arrives_still_fails_the_update_as_a_network_error() {
    // Arrange: the largest blob never gets through.
    let dir = tempfile::tempdir().unwrap();
    let (site, blob, _, publisher) = site(dir.path());
    let server = SlowServer::start(
        &site,
        Behaviour { drop_prefix: Some((blob.clone(), usize::MAX, 0)), ..Behaviour::default() },
    );
    let mut cfg = config(&dir.path().join("game"), vec![server.base.clone()], publisher.roots());
    cfg.download.attempts_per_mirror = 3;

    // Act
    let result = ops::update(&cfg, &DefaultTransport::new(), &Progress::default());

    // Assert: bounded: 3 rounds of 3 attempts, then a classified failure.
    let err = result.unwrap_err();
    assert_eq!(xlqy_launcher_core::error::kind_of(&err), xlqy_launcher_core::error::Kind::Network);
    assert_eq!(server.prefix_hits(), 9);
}

#[test]
fn the_manifest_survives_more_broken_transfers_than_small_file_rounds() {
    // Arrange: the manifest's first 5 GETs break off half way; the small
    // files keep their 2-attempt policy (config()).
    let dir = tempfile::tempdir().unwrap();
    let (site, _, _, publisher) = site(dir.path());
    let (manifest, len) = manifest_rel(&site);
    let server = SlowServer::start(
        &site,
        Behaviour { drop_prefix: Some((manifest.clone(), 5, len / 2)), ..Behaviour::default() },
    );
    let mut cfg = config(&dir.path().join("game"), vec![server.base.clone()], publisher.roots());
    cfg.download.attempts_per_mirror = 8;

    // Act
    let result = ops::update(&cfg, &DefaultTransport::new(), &Progress::default());

    // Assert
    let (_, report) = result.unwrap();
    assert_eq!(report.to, 1);
    assert_eq!(server.prefix_hits(), 6);
}

#[test]
fn a_broken_manifest_transfer_resumes_with_range_where_the_mirror_allows() {
    // Arrange: a Range-capable mirror (the backup); the manifest's first
    // GET breaks off half way.
    let dir = tempfile::tempdir().unwrap();
    let (site, _, _, publisher) = site(dir.path());
    let (manifest, len) = manifest_rel(&site);
    let server = SlowServer::start(
        &site,
        Behaviour { drop_prefix: Some((manifest.clone(), 1, len / 2)), honor_range: true, ..Behaviour::default() },
    );
    let cfg = config(&dir.path().join("game"), vec![server.base.clone()], publisher.roots());

    // Act
    let result = ops::update(&cfg, &DefaultTransport::new(), &Progress::default());

    // Assert: the second GET asked for the missing half only.
    result.unwrap();
    let gets: Vec<String> = server.paths().into_iter().filter(|p| p.starts_with(&manifest)).collect();
    assert_eq!(gets, vec![format!("{manifest} -"), format!("{manifest} {}", len / 2)]);
}
