//! A start checks the install-time packs and makes a damaged set again
//! (`packs`). In a file of its own: the pretend game writes to a path
//! taken from the environment of the whole test program.

mod common;

use std::fs;

use common::*;
use xlqy_launcher_core::launch::{launch, LaunchOptions};
use xlqy_launcher_core::layout::Layout;
use xlqy_launcher_core::ops;
use xlqy_launcher_core::progress::Progress;
use xlqy_launcher_core::transport::DefaultTransport;
use xlqy_launcher_core::xsb;

#[test]
fn the_first_start_after_an_update_makes_damaged_and_missing_packs_again() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let tree = dir.path().join("tree");
    write_tree(&tree, 1);
    for (path, seed) in [("ui/game-hud/bar.png", 1), ("ui/cursors/hand.png", 2)] {
        let file = tree.join("content/assets").join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, noise(900, seed)).unwrap();
    }
    let mut publisher = Publisher::new(dir.path());
    publisher.publish(&tree, 1, &[]);
    let site = publisher.assemble(&dir.path().join("site"));
    let cfg = config(&dir.path().join("game"), vec![site], publisher.roots());
    ops::update(&cfg, &DefaultTransport::new(), &Progress::default()).unwrap();
    let layout = Layout::new(&cfg.root);
    let version = layout.version_dir(1);
    let packs = version.join("content").join(xsb::XSB_DIR);
    let good = ["ui-cursors.xsb", "ui-game-hud.xsb"].map(|name| (name, fs::read(packs.join(name)).unwrap()));
    let mut bad = good[0].1.clone();
    *bad.last_mut().unwrap() ^= 1;
    fs::write(packs.join(good[0].0), bad).unwrap();
    fs::remove_file(packs.join(good[1].0)).unwrap();
    std::env::set_var("XLQY_TEST_OUT", dir.path().join("game-args.txt"));

    // Act
    let launched = launch(&layout, &LaunchOptions { extra_args: Vec::new(), wait: true }).unwrap();

    // Assert
    assert_eq!(launched.exit_code, Some(0));
    for (name, bytes) in &good {
        assert_eq!(&fs::read(packs.join(name)).unwrap(), bytes, "{name}");
    }
}
