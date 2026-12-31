//! A mirror that is still being filled: it has 0, 30 or 90 percent of the
//! files, gets more during the download, or has an old channel pointer.

mod common;

use std::fs;
use std::time::{Duration, Instant};

use common::hosts::{write_game, Mirror, Run, DOWN, FAST};
use common::slow_http::HangServer;
use xlqy_dist_core::store::blob_rel_path;
use xlqy_launcher_core::ops;
use xlqy_launcher_core::progress::Progress;
use xlqy_launcher_core::transport::DefaultTransport;

/// Take blobs away until `percent` of them are left; the paths taken.
fn leave(run: &Run, mirror: &Mirror, percent: usize) -> Vec<String> {
    let blobs = run.manifest.blobs.iter().enumerate();
    let gone = blobs.filter(|(i, _)| (i * 37) % 100 >= percent).map(|(_, blob)| blob_rel_path(&blob.sha256));
    let gone: Vec<String> = gone.collect();
    gone.iter().for_each(|rel| fs::remove_file(mirror.dir.path().join(rel)).unwrap());
    gone
}

/// 50 files from a slow full host (some 30 s) and a fast one with `percent` of them.
fn install_with(percent: usize) -> (Run, Mirror, Mirror, Duration) {
    let (full, filling) = (Mirror::rate(150_000), Mirror::rate(FAST * 2));
    let mut run = Run::new(&full.server.base, &[&full, &filling], &[&filling.server.base], 50);
    run.cfg.download.choose.as_mut().unwrap().look_after = Duration::from_secs(4);
    leave(&run, &filling, percent);
    let (report, took) = run.install();
    assert_eq!(report.unwrap().blobs_fetched, run.manifest.blobs.len());
    assert!(run.installed());
    println!("{percent} %: {took:?}, full {:?}, filling {:?}, {:?}", full.blobs(), filling.blobs(), run.choices());
    (run, full, filling, took)
}

#[test]
fn an_empty_host_sends_nothing_and_costs_nothing() {
    // Arrange, Act
    let (run, full, filling, took) = install_with(0);

    // Assert: asked for the pieces to measure with, now and then.
    assert_eq!(full.blobs().1, run.manifest.blobs.len());
    assert!(filling.blobs().0 <= 32, "{:?}", filling.server.paths());
    assert!(took < Duration::from_secs(60), "{took:?}");
}

#[test]
fn a_fast_host_with_few_files_does_not_win_the_whole_download() {
    // Arrange, Act
    let (run, full, filling, took) = install_with(30);

    // Assert: most files come from the full host, without vain questions.
    assert!(full.blobs().1 > run.manifest.blobs.len() * 6 / 10, "{:?}", run.choices());
    assert!(filling.blobs().1 < run.manifest.blobs.len() / 2, "{:?}", filling.blobs());
    assert!(took < Duration::from_secs(60), "{took:?}");
}

#[test]
fn a_fast_host_that_lacks_a_few_files_stays() {
    // Arrange, Act
    let (run, full, _filling, took) = install_with(90);

    // Assert: only what it lacks (and the piece) comes from elsewhere.
    assert!(full.blobs().1 <= run.manifest.blobs.len() / 5, "{:?}", run.choices());
    assert_eq!(run.choices().len(), 1, "{:?}", run.choices());
    assert!(took < Duration::from_secs(60), "{took:?}");
}

#[test]
fn a_host_that_was_empty_is_used_once_it_has_the_files() {
    // Arrange: the other one needs about 20 s for everything.
    let (full, filling) = (Mirror::rate(150_000), Mirror::rate(FAST));
    let run = Run::new(&full.server.base, &[&full, &filling], &[&filling.server.base], 80);
    leave(&run, &filling, 0);

    // Act
    let (report, took) = std::thread::scope(|scope| {
        scope.spawn(|| {
            std::thread::sleep(Duration::from_secs(2));
            filling.fill(&run.publisher);
        });
        run.install()
    });

    // Assert
    report.unwrap();
    assert!(run.installed());
    assert!(filling.blobs().1 > run.manifest.blobs.len() / 2, "{took:?} {:?}", run.choices());
}

/// Build 2 is on `new` alone; `old` still has the pointer to build 1.
fn publish_next(run: &mut Run, new: &Mirror) {
    write_game(&run.dir.path().join("tree"), 9);
    let tree = run.dir.path().join("tree");
    run.publisher.manifests.clear(); // a build of its own, small blobs again
    run.manifest = run.publisher.publish(&tree, 2, &[]);
    new.fill(&run.publisher);
}

#[test]
fn an_old_pointer_does_not_hide_an_update() {
    // Arrange: the source is blocked, the first mirror is behind.
    let (blocked, old, new) = (HangServer::start(), Mirror::rate(FAST), Mirror::rate(FAST));
    let mut run = Run::new(&blocked.http_base, &[&old, &new], &[&old.server.base, &new.server.base], 8);
    run.cfg.backup_urls = vec![old.server.base.clone(), new.server.base.clone()];
    run.install().0.unwrap();
    publish_next(&mut run, &new);

    // Act
    let check = ops::check_pointer(&run.cfg, &DefaultTransport::new(), &Progress::default()).unwrap();
    let (report, _) = run.install();

    // Assert
    assert!(check.update_available);
    assert_eq!(report.unwrap().to, 2);
}

#[test]
fn an_old_pointer_does_not_lead_back_or_stop_an_update() {
    // Arrange: build 2 is installed; then only the old mirror is quick.
    let (old, new) = (Mirror::rate(FAST), Mirror::rate(FAST));
    let mut run = Run::new(&new.server.base, &[&old, &new], &[&old.server.base], 8);
    publish_next(&mut run, &new);
    run.install().0.unwrap();
    run.cfg.base_urls = vec![DOWN.into()];
    run.cfg.backup_urls = vec![old.server.base.clone(), new.server.base.clone()];

    // Act
    let started = Instant::now();
    let check = ops::check_pointer(&run.cfg, &DefaultTransport::new(), &Progress::default()).unwrap();

    // Assert
    assert!(!check.update_available);
    assert_eq!(check.pointer.entry.build_seq, 2);
    assert!(started.elapsed() < Duration::from_secs(4));
}
