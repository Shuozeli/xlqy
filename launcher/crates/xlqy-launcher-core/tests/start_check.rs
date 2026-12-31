//! Which files a start looks at (`look.rs`), and that it refuses to start
//! the game when one is missing or has another size.

mod common;

use std::fs;
use std::path::Path;
use std::sync::Once;

use common::*;
use xlqy_launcher_core::error::{kind_of, Kind};
use xlqy_launcher_core::launch::{launch, LaunchOptions};
use xlqy_launcher_core::layout::Layout;
use xlqy_launcher_core::ops;
use xlqy_launcher_core::progress::Progress;
use xlqy_launcher_core::transport::DefaultTransport;

const LIBRARY: &str = "app/engine.dll";
const DATA: &str = "content/data/maps/苗疆竹林.xmap";
const ALL: &str = "all files";
const PROGRAM: &str = "program and folders";

struct Installed {
    dir: tempfile::TempDir,
    layout: Layout,
}

fn installed() -> Installed {
    static GAME_OUTPUT: Once = Once::new();
    GAME_OUTPUT.call_once(|| {
        std::env::set_var("XLQY_TEST_OUT", std::env::temp_dir().join("xlqy-start-check.txt"));
    });
    let dir = tempfile::tempdir().unwrap();
    let tree = dir.path().join("tree");
    write_tree(&tree, 1);
    fs::write(tree.join(LIBRARY), noise(50_000, 9)).unwrap();
    let mut publisher = Publisher::new(dir.path());
    publisher.publish(&tree, 1, &[]);
    let site = publisher.assemble(&dir.path().join("site"));
    let cfg = config(&dir.path().join("game"), vec![site], publisher.roots());
    ops::update(&cfg, &DefaultTransport::new(), &Progress::default()).unwrap();
    let layout = Layout::new(&cfg.root);
    Installed { dir, layout }
}

impl Installed {
    fn start(&self) -> anyhow::Result<()> {
        launch(&self.layout, &LaunchOptions { extra_args: Vec::new(), wait: true }).map(|_| ())
    }

    fn file(&self, path: &str) -> std::path::PathBuf {
        self.layout.version_dir(1).join(path)
    }

    /// What each start so far looked at, from the launcher's log.
    fn looks(&self) -> Vec<String> {
        const LINE: &str = "checked before the start: ";
        let mut looks = Vec::new();
        for log in fs::read_dir(self.dir.path().join("game/logs")).unwrap() {
            let text = fs::read_to_string(log.unwrap().path()).unwrap();
            looks.extend(text.lines().filter_map(|line| Some(line.split_once(LINE)?.1.split_once(',')?.0.to_owned())));
        }
        looks
    }
}

/// Start once, so that the next start is an ordinary one, let `damage`
/// change the version and start again: what the refusal says.
fn refusal_after(damage: impl FnOnce(&Path)) -> String {
    let game = installed();
    game.start().unwrap();
    damage(&game.layout.version_dir(1));

    let error = game.start().unwrap_err();

    assert_eq!(kind_of(&error), Kind::Integrity, "{error:#}");
    assert_eq!(game.looks(), [ALL], "the second game must not start");
    format!("{error:#}")
}

fn shorten(file: &Path) {
    writable(file);
    let length = fs::metadata(file).unwrap().len();
    fs::File::options().write(true).open(file).unwrap().set_len(length - 1).unwrap();
}

/// Installed files are read-only, which on Windows also stops a removal.
fn writable(file: &Path) {
    let mut mode = fs::metadata(file).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    mode.set_readonly(false);
    fs::set_permissions(file, mode).unwrap();
}

fn remove(file: &Path) {
    writable(file);
    fs::remove_file(file).unwrap();
}

fn remove_folder(folder: &Path) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            remove_folder(&path);
        } else {
            remove(&path);
        }
    }
    fs::remove_dir(folder).unwrap();
}

#[test]
fn a_missing_library_stops_the_start() {
    let refusal = refusal_after(|version| remove(&version.join(LIBRARY)));

    assert!(refusal.starts_with("app/engine.dll: file missing"), "{refusal}");
}

#[test]
fn a_shortened_library_stops_the_start() {
    let refusal = refusal_after(|version| shorten(&version.join(LIBRARY)));

    assert!(refusal.starts_with("app/engine.dll: size 49999 != 50000"), "{refusal}");
}

#[test]
fn a_deleted_assets_folder_stops_the_start() {
    let refusal = refusal_after(|version| remove_folder(&version.join("content/assets")));

    assert!(refusal.starts_with("content/assets"), "{refusal}");
}

#[test]
fn a_half_removed_version_stops_the_start() {
    let refusal = refusal_after(|version| {
        for number in 20..40 {
            remove(&version.join(format!("content/assets/ui/sprite{number}.png")));
        }
    });

    assert!(refusal.starts_with("content/assets/ui/sprite20.png: file missing"), "{refusal}");
}

#[test]
fn only_the_first_start_looks_at_all_files() {
    // Arrange
    let game = installed();

    // Act
    (0..3).for_each(|_| game.start().unwrap());

    // Assert
    assert_eq!(game.looks(), [ALL, PROGRAM, PROGRAM]);
}

#[test]
fn a_changed_folder_brings_one_more_look_at_all_files() {
    // Arrange
    let game = installed();
    game.start().unwrap();
    fs::write(game.file("content/data/maps/Thumbs.db"), b"x").unwrap();

    // Act
    (0..2).for_each(|_| game.start().unwrap());

    // Assert
    assert_eq!(game.looks(), [ALL, ALL, PROGRAM]);
}

#[test]
fn a_shortened_data_file_is_found_after_a_game_that_did_not_end_properly() {
    // Arrange
    let game = installed();
    game.start().unwrap();
    shorten(&game.file(DATA));

    // Act
    let ordinary = game.start();
    fs::write(game.file(".inuse-0"), "open\n").unwrap();
    let refused = [game.start(), game.start()].map(|start| format!("{:#}", start.unwrap_err()));

    // Assert
    assert!(ordinary.is_ok(), "the ordinary look sees only the folders of the data");
    assert!(refused.iter().all(|error| error.starts_with(DATA)), "{refused:?}");
}
