//! Running-game rules with several game windows (多开, design §4.7):
//! starting the game while it runs opens another window; installing,
//! updating and repairing wait until every window has exited.
//! (Own test binary: launching runs the stand-in game, which writes to the
//! process-wide `XLQY_TEST_OUT`.)

mod common;

use std::fs;

use common::*;
use xlqy_launcher_core::error::{kind_of, Kind};
use xlqy_launcher_core::launch::{launch, LaunchOptions};
use xlqy_launcher_core::layout::Layout;
use xlqy_launcher_core::ops;
use xlqy_launcher_core::progress::Progress;
use xlqy_launcher_core::running::{hold_in_use, running_versions, slot_inuse_path};
use xlqy_launcher_core::transport::{DefaultTransport, Transport};

struct Fixture {
    _dir: tempfile::TempDir,
    publisher: Publisher,
    root: std::path::PathBuf,
    base: std::path::PathBuf,
    sites: usize,
    last_site: String,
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
            last_site: String::new(),
        }
    }
    /// Publish variant `seq` and try to install it.
    fn ship(&mut self, seq: u64) -> anyhow::Result<()> {
        let tree = self.base.join(format!("tree{seq}"));
        write_tree(&tree, seq);
        self.publisher.publish(&tree, seq, &[]);
        self.sites += 1;
        let site = self.publisher.assemble(&self.base.join(format!("site{}", self.sites)));
        self.last_site = site.clone();
        let cfg = config(&self.root, vec![site], self.publisher.roots());
        ops::update(&cfg, &DefaultTransport::new() as &dyn Transport, &Progress::default()).map(|_| ())
    }
    fn layout(&self) -> Layout {
        Layout::new(&self.root)
    }
    fn current(&self) -> u64 {
        ops::status(&self.layout()).unwrap().current.unwrap().build_seq
    }
}

/// A second game window holding its own `.inuse-<slot>` (Electron inuse.js).
fn window(layout: &Layout, seq: u64, slot: usize) -> fs::File {
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(slot_inuse_path(&layout.version_dir(seq), slot))
        .unwrap();
    file.lock().unwrap();
    file
}

#[test]
fn launch_while_the_game_runs_starts_another_window() {
    // Arrange
    let mut fx = Fixture::new();
    fx.ship(1).unwrap();
    let layout = fx.layout();
    let first = window(&layout, 1, 0);
    let out = fx.base.join("second-window-args.txt");
    std::env::set_var("XLQY_TEST_OUT", &out);
    let opts = LaunchOptions { extra_args: vec!["--second".into()], wait: true };

    // Act
    let launched = launch(&layout, &opts);

    // Assert
    let launched = launched.expect("a running game must not block another window");
    assert_eq!(launched.build_seq, 1);
    assert_eq!(launched.exit_code, Some(0));
    assert!(fs::read_to_string(&out).unwrap().contains("--second"));
    assert_eq!(running_versions(&layout), vec![1], "the first window still holds the version");
    drop(first);
}

#[test]
fn update_while_any_window_runs_is_refused_until_the_last_exits() {
    // Arrange
    let mut fx = Fixture::new();
    fx.ship(1).unwrap();
    let layout = fx.layout();
    let legacy = hold_in_use(&layout.version_dir(1)).unwrap();
    let third = window(&layout, 1, 2);

    // Act
    let refused = fx.ship(2);
    drop(legacy);
    let still_refused = fx.ship(3);
    drop(third);
    let updated = fx.ship(4);

    // Assert
    assert_eq!(kind_of(&refused.unwrap_err()), Kind::GameRunning);
    assert_eq!(kind_of(&still_refused.unwrap_err()), Kind::GameRunning);
    assert!(updated.is_ok());
    assert_eq!(fx.current(), 4);
}

#[test]
fn repair_while_a_window_runs_is_refused() {
    // Arrange
    let mut fx = Fixture::new();
    fx.ship(1).unwrap();
    let layout = fx.layout();
    xlqy_launcher_core::fsutil::remove_file(&layout.version_dir(1).join("content/data/version.txt")).unwrap();
    let cfg = config(&fx.root, vec![fx.last_site.clone()], fx.publisher.roots());
    let running = window(&layout, 1, 4);

    // Act
    let refused = ops::verify(&cfg, Some(&DefaultTransport::new()), &Progress::default());

    // Assert
    assert_eq!(kind_of(&refused.unwrap_err()), Kind::GameRunning);
    drop(running);
}
