//! An update takes the sprite and map packs of the installed version when
//! the pictures they are made from did not change, and makes them otherwise.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::*;
use xlqy_launcher_core::layout::Layout;
use xlqy_launcher_core::ops::{self, Config};
use xlqy_launcher_core::progress::Progress;
use xlqy_launcher_core::transport::DefaultTransport;

const SPRITES: &str = "xsf/enemies/sheets/abc1.xsp";
const MAPS: &str = "xsm/tiles/七星洞.xmp";

struct Fixture {
    _dir: tempfile::TempDir,
    work: PathBuf,
    tree: PathBuf,
    publisher: Publisher,
}

impl Fixture {
    /// Build 1 installed.
    fn installed() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let work = dir.path().to_path_buf();
        let tree = work.join("tree");
        write_tree_with_big_sheet(&tree);
        let publisher = Publisher::new(&work);
        let mut fixture = Self { _dir: dir, work, tree, publisher };
        fixture.update(1);
        fixture
    }

    /// Publish the tree as build `n` and install it; what the launcher log
    /// says about packs that were taken over.
    fn update(&mut self, n: u64) -> Vec<String> {
        fs::write(self.tree.join("content/data/version.txt"), format!("v{n}")).unwrap();
        self.publisher.publish(&self.tree, n, &[]);
        let site = self.publisher.assemble(&self.work.join(format!("site{n}")));
        let cfg = self.config(site);
        ops::update(&cfg, &DefaultTransport::new(), &Progress::default()).unwrap();
        let logs = Layout::new(&cfg.root).root.join("logs");
        let text: String = fs::read_dir(logs).unwrap().map(|file| fs::read_to_string(file.unwrap().path()).unwrap()).collect();
        text.lines().filter(|line| line.contains(&format!("taken over from build {}", n - 1))).map(str::to_owned).collect()
    }

    fn config(&self, site: String) -> Config {
        config(&self.work.join("game"), vec![site], self.publisher.roots())
    }

    fn assets(&self, n: u64) -> PathBuf {
        self.work.join(format!("game/versions/{n}/content/assets"))
    }

    fn pack(&self, n: u64, pack: &str) -> Vec<u8> {
        fs::read(self.assets(n).join(pack)).unwrap()
    }
}

/// The size of the common sheet with one colour.
fn other_sheet() -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, 4100, 4);
    encoder.set_color(png::ColorType::Indexed);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_palette(vec![9, 9, 9]);
    encoder.write_header().unwrap().write_image_data(&vec![0; 4100 * 4]).unwrap();
    out
}

fn write_bytes(path: &Path, bytes: &[u8]) {
    let mut permissions = fs::metadata(path).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    fs::set_permissions(path, permissions).unwrap();
    fs::write(path, bytes).unwrap();
}

#[test]
fn packs_are_taken_over_when_no_picture_changed() {
    // Arrange
    let mut f = Fixture::installed();

    // Act
    let taken = f.update(2);

    // Assert
    assert_eq!(taken.len(), 2, "{taken:?}");
    for pack in [SPRITES, MAPS, "xsf/index.txt", "xsm/index.txt", "xsf/sums.txt", "xsm/sums.txt"] {
        assert_eq!(f.pack(2, pack), f.pack(1, pack), "{pack}");
    }
}

#[test]
fn a_changed_sheet_makes_only_the_sprite_packs_again() {
    // Arrange
    let mut f = Fixture::installed();
    let sheet = f.tree.join("content/assets/enemies/sheets/abc1.png");
    fs::write(&sheet, other_sheet()).unwrap();

    // Act
    let taken = f.update(2);

    // Assert
    assert_eq!(taken.len(), 1, "{taken:?}");
    assert!(taken[0].contains("assets/xsm"));
    assert_ne!(f.pack(2, SPRITES), f.pack(1, SPRITES));
    assert_eq!(f.pack(2, MAPS), f.pack(1, MAPS));
}

#[test]
fn another_grid_makes_the_sprite_packs_again() {
    // Arrange: the same picture, cut otherwise.
    let mut f = Fixture::installed();
    let table = f.tree.join("content/data/sprites/actor_sprites.json");
    let text = fs::read_to_string(&table).unwrap().replace("\"dirs\":2", "\"dirs\":1");
    fs::write(&table, text).unwrap();

    // Act
    let taken = f.update(2);

    // Assert
    assert_eq!(taken.len(), 1, "{taken:?}");
    assert_ne!(f.pack(2, SPRITES), f.pack(1, SPRITES));
}

#[test]
fn a_new_map_picture_makes_the_map_packs_again() {
    // Arrange
    let mut f = Fixture::installed();
    let tiles = f.tree.join("content/assets/tiles/七星洞");
    let first = fs::read_dir(&tiles).unwrap().next().unwrap().unwrap().path();
    fs::copy(first, tiles.join("另一张.png")).unwrap();

    // Act
    let taken = f.update(2);

    // Assert
    assert_eq!(taken.len(), 1, "{taken:?}");
    assert!(taken[0].contains("assets/xsf"));
    assert_ne!(f.pack(2, MAPS), f.pack(1, MAPS));
}

#[test]
fn packs_that_were_changed_are_made_again() {
    // Arrange
    let mut f = Fixture::installed();
    let good = f.pack(1, SPRITES);
    let pack = f.assets(1).join(SPRITES);
    let mut bad = good.clone();
    *bad.last_mut().unwrap() ^= 1;
    write_bytes(&pack, &bad);
    fs::remove_file(f.assets(1).join(MAPS)).unwrap();

    // Act
    let taken = f.update(2);

    // Assert
    assert_eq!(taken.len(), 0, "{taken:?}");
    assert_eq!(f.pack(2, SPRITES), good);
    assert!(f.assets(2).join(MAPS).is_file());
}

#[test]
fn packs_of_another_format_are_made_again() {
    // Arrange: the list of an older launcher.
    let mut f = Fixture::installed();
    write_bytes(&f.assets(1).join("xsf/index.txt"), b"xlqy-xsf 1\nenemies/sheets/abc1.png\n");
    fs::remove_file(f.assets(1).join("xsf/sums.txt")).unwrap();

    // Act
    let taken = f.update(2);

    // Assert
    assert_eq!(taken.len(), 1, "{taken:?}");
    assert!(f.pack(2, "xsf/index.txt").starts_with(b"xlqy-xsf 2\n"));
}
