//! An update takes the block pictures of the installed version by the signed
//! manifests, without reading them; whatever does not fit is made again.

mod common;

use std::fs;
use std::path::Path;

use common::*;
use xlqy_launcher_core::layout::Layout;
use xlqy_launcher_core::ops;
use xlqy_launcher_core::progress::Progress;
use xlqy_launcher_core::transport::DefaultTransport;

const RED: &str = "content/assets/bc/ui/red.xbp";
const BLUE: &str = "content/assets/bc/ui/blue.xbp";
const INDEX: &str = "content/assets/bc/index.txt";

fn webp(colour: [u8; 4]) -> Vec<u8> {
    let mut out = Vec::new();
    image_webp::WebPEncoder::new(&mut out).encode(&colour.repeat(64), 8, 8, image_webp::ColorType::Rgba8).unwrap();
    out
}

/// Install build 1, let `between` change what is installed, then update to
/// build 2, which has the recipe `red` for the red picture. Returns the
/// last "pictures" line of the log.
fn update(dir: &Path, red: &str, between: impl FnOnce(&Path)) -> (Layout, String) {
    let mut publisher = Publisher::new(dir);
    let tree = dir.join("tree");
    write_tree(&tree, 1);
    let assets = tree.join("content/assets");
    fs::create_dir_all(assets.join("hd/ui")).unwrap();
    fs::create_dir_all(assets.join("bc")).unwrap();
    fs::write(assets.join("hd/ui/red.webp"), webp([250, 0, 0, 255])).unwrap();
    fs::write(assets.join("hd/ui/blue.webp"), webp([0, 0, 250, 255])).unwrap();
    let layout = Layout::new(dir.join("game"));
    let mut between = Some(between);
    for (build, red) in [(1, "1\t1\tcut"), (2, red)] {
        let recipe = format!("xlqy-xbp 1 400\nbc/ui/red.xbp\t{red}\thd/ui/red.webp\nbc/ui/blue.xbp\t1\t1\tcut\thd/ui/blue.webp\n");
        fs::write(assets.join("bc/recipe.txt"), recipe).unwrap();
        fs::write(tree.join("content/data/version.txt"), format!("v{build}")).unwrap();
        publisher.publish(&tree, build, &[]);
        let site = publisher.assemble(&dir.join(format!("site{build}")));
        let cfg = config(&layout.root, vec![site], publisher.roots());
        ops::update(&cfg, &DefaultTransport::new(), &Progress::default()).unwrap();
        if build == 1 {
            between.take().unwrap()(&layout.version_dir(1));
        }
    }
    let log = fs::read_to_string(layout.log_file()).unwrap();
    let line = log.lines().rfind(|line| line.contains(" pictures, ")).unwrap().to_owned();
    (layout, line)
}

fn write(path: &Path, bytes: &[u8]) {
    let mut permissions = fs::metadata(path).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    fs::set_permissions(path, permissions).unwrap();
    fs::write(path, bytes).unwrap();
}

#[test]
fn unchanged_pictures_are_taken_over() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();

    // Act
    let (layout, line) = update(dir.path(), "1\t1\tcut", |_| ());

    // Assert
    assert!(line.contains("0 made, 2 from an older version"), "{line}");
    for file in [RED, BLUE, INDEX] {
        assert_eq!(fs::read(layout.version_dir(1).join(file)).unwrap(), fs::read(layout.version_dir(2).join(file)).unwrap());
    }
}

#[test]
fn another_recipe_line_makes_the_picture_again() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();

    // Act
    let (_, line) = update(dir.path(), "1\t1\twhole", |_| ());

    // Assert
    assert!(line.contains("1 made, 1 from an older version"), "{line}");
}

#[test]
fn a_cut_off_picture_is_made_again() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();

    // Act
    let (layout, line) = update(dir.path(), "1\t1\tcut", |old| write(&old.join(RED), b"XBP1"));

    // Assert
    assert!(line.contains("1 made, 1 from an older version"), "{line}");
    assert!(fs::metadata(layout.version_dir(2).join(RED)).unwrap().len() > 4);
}

#[test]
fn pictures_of_another_encoder_are_made_again() {
    // Arrange: keys that this launcher would not write.
    let dir = tempfile::tempdir().unwrap();
    let other_keys = |old: &Path| {
        let index = old.join(INDEX);
        let text = fs::read_to_string(&index).unwrap();
        let lines = text.lines().map(|line| match line.split('\t').collect::<Vec<_>>()[..] {
            [target, _, size, sha256] => format!("{target}\t{}\t{size}\t{sha256}\n", "0".repeat(64)),
            _ => format!("{line}\n"),
        });
        write(&index, lines.collect::<String>().as_bytes());
    };

    // Act
    let (_, line) = update(dir.path(), "1\t1\tcut", other_keys);

    // Assert
    assert!(line.contains("2 made, 0 from an older version"), "{line}");
}
