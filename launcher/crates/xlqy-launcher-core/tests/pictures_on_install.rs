//! A release that has only the small WebP pictures and `assets/bc/recipe.txt`:
//! the install makes the blocks, an update takes them over, a repair makes
//! damaged ones again (docs/design/pictures-made-on-install.md).

mod common;

use std::fs;
use std::path::Path;

use common::*;
use xlqy_launcher_core::layout::Layout;
use xlqy_launcher_core::ops;
use xlqy_launcher_core::progress::Progress;
use xlqy_launcher_core::transport::DefaultTransport;
use xlqy_launcher_core::xbp;

const RED: &str = "content/assets/bc/ui/red.xbp";
const BLUE: &str = "content/assets/bc/ui/blue.xbp";

fn webp(colour: [u8; 4]) -> Vec<u8> {
    let mut out = Vec::new();
    image_webp::WebPEncoder::new(&mut out)
        .encode(&colour.repeat(64), 8, 8, image_webp::ColorType::Rgba8)
        .unwrap();
    out
}

fn write_pictures(tree: &Path, red: [u8; 4]) {
    let assets = tree.join("content/assets");
    fs::create_dir_all(assets.join("hd/ui")).unwrap();
    fs::create_dir_all(assets.join("bc")).unwrap();
    fs::write(assets.join("hd/ui/red.webp"), webp(red)).unwrap();
    fs::write(assets.join("hd/ui/blue.webp"), webp([0, 0, 250, 255])).unwrap();
    fs::write(
        assets.join("bc/recipe.txt"),
        "xlqy-xbp 1 400\n\
         bc/ui/red.xbp\t1\t1\tcut\thd/ui/red.webp\n\
         bc/ui/blue.xbp\t1\t1\tcut\thd/ui/blue.webp\n",
    )
    .unwrap();
}

/// Builds 1 (and 2, with another red picture) installed one after the other.
fn installed(dir: &Path, builds: u64) -> (ops::Config, Layout) {
    let mut publisher = Publisher::new(dir);
    let mut cfg = None;
    for build in 1..=builds {
        let tree = dir.join(format!("tree{build}"));
        write_tree(&tree, build);
        write_pictures(&tree, [250, build as u8 * 40, 0, 255]);
        publisher.publish(&tree, build, &[]);
        let site = publisher.assemble(&dir.join(format!("site{build}")));
        let next = config(&dir.join("game"), vec![site], publisher.roots());
        ops::update(&next, &DefaultTransport::new(), &Progress::default()).unwrap();
        cfg = Some(next);
    }
    let cfg = cfg.unwrap();
    let layout = Layout::new(&cfg.root);
    (cfg, layout)
}

#[test]
fn an_install_makes_the_pictures_of_the_recipe() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();

    // Act
    let (_, layout) = installed(dir.path(), 1);

    // Assert
    let version = layout.version_dir(1);
    assert!(fs::read(version.join(RED)).unwrap().starts_with(b"XBP1"));
    assert!(fs::read(version.join(BLUE)).unwrap().starts_with(b"XBP1"));
    assert_eq!(xbp::first_missing(&version).unwrap(), None);
}

#[test]
fn an_update_makes_only_the_changed_picture_anew() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();

    // Act
    let (_, layout) = installed(dir.path(), 2);

    // Assert
    let (old, new) = (layout.version_dir(1), layout.version_dir(2));
    assert_eq!(fs::read(new.join(BLUE)).unwrap(), fs::read(old.join(BLUE)).unwrap());
    assert_ne!(fs::read(new.join(RED)).unwrap(), fs::read(old.join(RED)).unwrap());
}

#[test]
fn a_repair_makes_a_damaged_picture_again() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let (cfg, layout) = installed(dir.path(), 1);
    let red = layout.version_dir(1).join(RED);
    let good = fs::read(&red).unwrap();
    fs::write(&red, b"XBP1 broken").unwrap();

    // Act
    ops::verify(&cfg, Some(&DefaultTransport::new()), &Progress::default()).unwrap();

    // Assert
    assert_eq!(fs::read(&red).unwrap(), good);
}
