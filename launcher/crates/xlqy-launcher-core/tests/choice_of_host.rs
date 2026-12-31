//! The download comes from the host that is fast for this player
//! (`choice.rs`, `download/chosen.rs`). Real HTTP against in-process servers
//! of a set speed; the pointer's signed list names the mirrors.

mod common;

use std::fs;
use std::time::{Duration, Instant};

use common::hosts::{Mirror, Run, DOWN, FAST, SLOW};
use common::slow_http::{Behaviour, HangServer};
use xlqy_dist_core::store::blob_rel_path;
use xlqy_launcher_core::error::{kind_of, Kind};
use xlqy_launcher_core::ops;
use xlqy_launcher_core::progress::Progress;
use xlqy_launcher_core::transport::DefaultTransport;

#[test]
fn a_dead_host_does_not_delay_the_start() {
    // Arrange: the first host accepts and never answers, the second refuses.
    let (hangs, mirror) = (HangServer::start(), Mirror::rate(FAST));
    let mut run = Run::new(&hangs.http_base, &[&mirror], &[DOWN, &mirror.server.base], 6);
    run.cfg.backup_urls = vec![DOWN.into(), mirror.server.base.clone()];

    // Act
    let (report, took) = run.install();

    // Assert
    assert_eq!(report.unwrap().blobs_fetched, run.manifest.blobs.len());
    assert!(run.installed());
    assert!(took < Duration::from_secs(10), "{took:?}");
}

#[test]
fn a_host_that_is_slow_from_the_start_is_not_used() {
    // Arrange
    let (slow, fast) = (Mirror::rate(SLOW), Mirror::rate(FAST));
    let run = Run::new(&slow.server.base, &[&slow, &fast], &[&fast.server.base], 8);

    // Act
    let (report, _) = run.install();

    // Assert: the slow one sent pieces for the measure, no file.
    report.unwrap();
    assert_eq!(fast.blobs().1, run.manifest.blobs.len());
    assert!(slow.blobs().1 <= 1, "{:?}", slow.server.paths());
}

#[test]
fn about_equally_fast_hosts_mean_the_first_of_the_list() {
    // Arrange
    let (first, last) = (Mirror::rate(FAST), Mirror::rate(FAST));
    let run = Run::new(&first.server.base, &[&first, &last], &[&last.server.base], 8);

    // Act
    let (report, _) = run.install();

    // Assert
    report.unwrap();
    assert_eq!(first.blobs().1, run.manifest.blobs.len());
    assert!(last.blobs().1 <= 1, "{:?}", last.server.paths());
}

#[test]
fn a_host_that_becomes_slow_is_left_and_finished_files_stay() {
    // Arrange: fast for the first requests, then a trickle.
    let after = Some((12, SLOW));
    let first = Mirror::new(Behaviour { rate: 600_000, rate_after: after, honor_range: true, ..Behaviour::default() });
    let second = Mirror::rate(500_000);
    let run = Run::new(&first.server.base, &[&first, &second], &[&second.server.base], 40);

    // Act
    let (report, _) = run.install();

    // Assert
    assert_eq!(report.unwrap().blobs_fetched, run.manifest.blobs.len());
    let (from_first, from_second) = (first.blobs().1, second.blobs().1);
    assert!(from_first > 1 && from_second > 10, "{from_first} {from_second} {:?}", run.choices());
    // Only what was in the air was asked of both (and pieces to measure).
    assert!(from_first + from_second <= run.manifest.blobs.len() + run.cfg.download.concurrency + 8);
    assert!(run.choices().len() <= 2, "{:?}", run.choices());
}

#[test]
fn a_host_that_stalls_is_replaced() {
    // Arrange: it wins the race, then goes silent within every file.
    let silent = Some(("v1/blobs/".to_owned(), 100_000, Duration::from_secs(5)));
    let first = Mirror::new(Behaviour { stall_after: silent, honor_range: true, ..Behaviour::default() });
    let second = Mirror::rate(FAST);
    let mut run = Run::new(&first.server.base, &[&first, &second], &[&second.server.base], 8);
    run.cfg.download.choose.as_mut().unwrap().look_after = Duration::from_secs(60);

    // Act
    let (report, took) = run.install();

    // Assert
    report.unwrap();
    assert!(run.installed());
    assert!(run.choices().iter().any(|line| line.contains("no byte for")), "{:?}", run.choices());
    assert!(took < Duration::from_secs(15), "{took:?}");
}

#[test]
fn wrong_bytes_are_refused_and_the_host_is_left() {
    // Arrange: the fastest host sends damaged files.
    let wrong = Mirror::new(Behaviour { corrupt_prefix: Some("v1/blobs/".into()), ..Behaviour::default() });
    let right = Mirror::rate(300_000);
    let run = Run::new(&wrong.server.base, &[&wrong, &right], &[&right.server.base], 12);

    // Act
    let (report, _) = run.install();

    // Assert
    assert_eq!(report.unwrap().blobs_fetched, run.manifest.blobs.len());
    assert!(run.installed());
    assert!(wrong.blobs().0 <= run.cfg.download.concurrency + 1, "{:?}", wrong.server.paths());
}

#[test]
fn when_all_are_slow_it_goes_on_without_jumping() {
    // Arrange
    let (first, second) = (Mirror::rate(100_000), Mirror::rate(110_000));
    let run = Run::new(&first.server.base, &[&first, &second], &[&second.server.base], 9);

    // Act
    let (report, _) = run.install();

    // Assert
    report.unwrap();
    assert_eq!(run.choices().len(), 1, "{:?}", run.choices());
    assert_eq!(first.blobs().1, run.manifest.blobs.len());
}

#[test]
fn offline_is_told_soon() {
    // Arrange
    let run = Run::new(DOWN, &[], &[], 2);
    let mut cfg = run.cfg.clone();
    cfg.backup_urls = vec!["http://127.0.0.1:2/".into()];

    // Act
    let started = Instant::now();
    let error = ops::update(&cfg, &DefaultTransport::new(), &Progress::default()).unwrap_err();

    // Assert
    assert_eq!(kind_of(&error), Kind::Network, "{error:#}");
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_host_added_to_the_signed_list_is_used_without_a_new_launcher() {
    // Arrange: the launcher knows only its own host; the list names another.
    let (own, added) = (Mirror::rate(SLOW), Mirror::rate(FAST));
    let run = Run::new(&own.server.base, &[&own, &added], &[DOWN, &added.server.base], 8);
    assert!(run.cfg.backup_urls.is_empty());

    // Act
    let (report, _) = run.install();

    // Assert
    report.unwrap();
    assert_eq!(added.blobs().1, run.manifest.blobs.len());
}

#[test]
fn a_host_that_is_not_in_the_signed_list_sends_no_file() {
    // Arrange: built into the launcher, taken off the list since.
    let (listed, removed) = (Mirror::rate(300_000), Mirror::rate(FAST));
    let mut run = Run::new(DOWN, &[&listed, &removed], &[&listed.server.base], 6);
    run.cfg.backup_urls = vec![removed.server.base.clone()];

    // Act
    let (report, _) = run.install();

    // Assert
    report.unwrap();
    assert_eq!(listed.blobs().1, run.manifest.blobs.len());
    assert_eq!(removed.blobs().0, 0, "{:?}", removed.server.paths());
}

#[test]
fn a_file_that_the_chosen_host_lacks_comes_from_another() {
    // Arrange
    let (first, second) = (Mirror::rate(FAST), Mirror::rate(500_000));
    let run = Run::new(&first.server.base, &[&first, &second], &[&second.server.base], 8);
    let lacking = blob_rel_path(&run.manifest.blobs[3].sha256);
    fs::remove_file(first.dir.path().join(&lacking)).unwrap();

    // Act
    let (report, _) = run.install();

    // Assert
    report.unwrap();
    assert!(second.server.paths().iter().any(|p| p.starts_with(&lacking)));
    assert_eq!(first.blobs().1, run.manifest.blobs.len());
}

#[test]
fn a_blocked_player_with_a_dead_first_mirror_is_served_soon() {
    // Arrange: neither the CDN nor the first mirror ever answers; the time
    // limits are those of the players.
    let (blocked, dead, mirror) = (HangServer::start(), HangServer::start(), Mirror::rate(FAST));
    let mut run = Run::new(&blocked.https_base, &[&mirror], &[&dead.http_base, &mirror.server.base], 6);
    run.cfg.backup_urls = vec![dead.http_base.clone(), mirror.server.base.clone()];
    run.cfg.fetch = Default::default();
    run.cfg.download = xlqy_launcher_core::download::DownloadOptions { choose: Some(Default::default()), ..Default::default() };

    // Act
    let started = Instant::now();
    let check = ops::check_pointer(&run.cfg, &DefaultTransport::new(), &Progress::default());
    let checked = started.elapsed();
    let (report, took) = run.install();

    // Assert
    assert!(check.unwrap().update_available);
    report.unwrap();
    println!("check {checked:?}, install {took:?}");
    assert!(checked < Duration::from_secs(6) && took < Duration::from_secs(12), "{checked:?} {took:?}");
}
