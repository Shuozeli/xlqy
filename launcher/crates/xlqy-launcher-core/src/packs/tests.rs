use std::sync::atomic::Ordering;
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use super::*;

fn quiet(_: &str) {}

/// A grey picture of 4 x 4 pixels.
fn picture(shade: u8) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, 4, 4);
    encoder.set_color(png::ColorType::GrayscaleAlpha);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().unwrap().write_image_data(&[shade, 255].repeat(16)).unwrap();
    out
}

/// A version with one sprite sheet, two map folders and one small picture,
/// and its packs as an install makes them.
fn installed() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let actors = br#"{"a":{"category":"enemies","id":"abc1","frames":2,"dirs":2}}"#;
    for (path, bytes) in [
        (xsf::SPRITES_JSON, actors.to_vec()),
        ("assets/enemies/sheets/abc1.png", picture(1)),
        ("assets/tiles/七星洞/1.png", picture(2)),
        ("assets/img/树木/1.png", picture(3)),
        ("assets/ui/game-hud/bar.png", picture(4)),
    ] {
        let file = dir.path().join(CONTENT_SUBDIR).join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, bytes).unwrap();
    }
    let progress = Progress::default();
    xsf::optimize_version(dir.path(), 1, &progress, &quiet).unwrap();
    xsb::pack_version(dir.path(), &progress, &quiet).unwrap();
    dir
}

/// One pack of each kind.
const PACKS: [&str; 3] = [
    "assets/xsf/enemies/sheets/abc1.xsp",
    "assets/xsm/tiles/七星洞.xmp",
    "assets/xsb/ui-game-hud.xsb",
];

fn at(dir: &tempfile::TempDir, path: &str) -> PathBuf {
    dir.path().join(CONTENT_SUBDIR).join(path)
}

/// What [`restore`] says about the folders it makes again.
fn look(dir: &tempfile::TempDir, look: Look) -> Vec<String> {
    let lines = Mutex::new(Vec::new());
    let log = |line: &str| lines.lock().unwrap().push(line.to_owned());
    restore(dir.path(), look, 1, &Progress::default(), &log).unwrap();
    lines.into_inner().unwrap().into_iter().filter(|line| line.contains("making the packs again")).collect()
}

/// Change the last byte, but neither the size nor the time of change.
fn spoil(file: &Path) {
    let changed = fs::metadata(file).unwrap().modified().unwrap();
    let mut bytes = fs::read(file).unwrap();
    *bytes.last_mut().unwrap() ^= 1;
    fs::write(file, bytes).unwrap();
    set_time(file, changed);
}

fn set_time(file: &Path, time: SystemTime) {
    fs::File::options().write(true).open(file).unwrap().set_modified(time).unwrap();
}

fn forget_sums(dir: &tempfile::TempDir) {
    for folder in FOLDERS {
        fs::remove_file(at(dir, folder.path).join(SUMS_FILE)).unwrap();
    }
}

#[test]
fn fresh_packs_are_left_alone_by_every_look() {
    // Arrange
    let dir = installed();

    // Act
    let said = [Look::Quick, Look::Bytes, Look::Repair].map(|kind| look(&dir, kind));

    // Assert
    assert_eq!(said, [const { Vec::<String>::new() }; 3]);
}

#[test]
fn a_quick_look_at_unchanged_packs_reads_no_pack() {
    // Arrange
    let dir = installed();
    let progress = Progress::default();

    // Act
    restore(dir.path(), Look::Quick, 1, &progress, &quiet).unwrap();

    // Assert
    assert_eq!(progress.phase(), Phase::Idle);
    assert_eq!(progress.total_bytes.load(Ordering::Relaxed), 0);
}

#[test]
fn a_start_notices_a_missing_pack_of_each_kind() {
    // Arrange
    let cases = PACKS.map(|pack| (installed(), pack));

    // Act
    let said = cases.each_ref().map(|(dir, pack)| {
        let good = fs::read(at(dir, pack)).unwrap();
        fs::remove_file(at(dir, pack)).unwrap();
        (look(dir, Look::Quick).len(), fs::read(at(dir, pack)).unwrap() == good)
    });

    // Assert
    assert_eq!(said, [(1, true); 3]);
}

#[test]
fn a_start_notices_a_shortened_pack_of_each_kind() {
    // Arrange
    let cases = PACKS.map(|pack| (installed(), pack));

    // Act
    let said = cases.each_ref().map(|(dir, pack)| {
        let good = fs::read(at(dir, pack)).unwrap();
        fs::write(at(dir, pack), &good[..good.len() - 1]).unwrap();
        (look(dir, Look::Quick).len(), fs::read(at(dir, pack)).unwrap() == good)
    });

    // Assert
    assert_eq!(said, [(1, true); 3]);
}

#[test]
fn a_damaged_byte_is_found_by_a_look_at_every_byte() {
    // Arrange
    let cases = PACKS.map(|pack| (installed(), pack));

    // Act
    let said = cases.each_ref().map(|(dir, pack)| {
        let good = fs::read(at(dir, pack)).unwrap();
        spoil(&at(dir, pack));
        let quick = look(dir, Look::Quick).len();
        let every = look(dir, Look::Bytes).len();
        (quick, every, fs::read(at(dir, pack)).unwrap() == good)
    });

    // Assert
    assert_eq!(said, [(0, 1, true); 3]);
}

#[test]
fn a_pack_written_to_later_is_hashed_at_the_start() {
    // Arrange
    let dir = installed();
    let pack = at(&dir, PACKS[0]);
    spoil(&pack);
    set_time(&pack, SystemTime::now() + Duration::from_secs(5));

    // Act
    let said = look(&dir, Look::Quick);

    // Assert
    assert_eq!(said, ["assets/xsf: enemies/sheets/abc1.xsp is damaged; making the packs again"]);
}

#[test]
fn a_copied_game_is_hashed_once_and_kept() {
    // Arrange
    let dir = installed();
    let later = SystemTime::now() + Duration::from_secs(5);
    PACKS.iter().for_each(|pack| set_time(&at(&dir, pack), later));

    // Act
    let said = look(&dir, Look::Quick);
    let second = Progress::default();
    restore(dir.path(), Look::Quick, 1, &second, &quiet).unwrap();

    // Assert
    assert!(said.is_empty(), "{said:?}");
    assert_eq!(second.phase(), Phase::Idle);
}

#[test]
fn whole_packs_of_an_older_launcher_are_taken_over_until_a_repair() {
    // Arrange
    let dir = installed();
    forget_sums(&dir);

    // Act
    let first = look(&dir, Look::Quick);
    let every = look(&dir, Look::Bytes);
    let repair = look(&dir, Look::Repair);
    let second_repair = look(&dir, Look::Repair);

    // Assert
    assert_eq!((first.len(), every.len(), repair.len(), second_repair.len()), (0, 0, 3, 0));
    assert!(repair.iter().all(|line| line.contains(OLD_LAUNCHER)), "{repair:?}");
}

#[test]
fn a_shortened_or_missing_pack_of_an_older_launcher_is_made_again() {
    // Arrange
    let cases = PACKS.map(|pack| [true, false].map(|short| (installed(), pack, short)));

    // Act
    let said = cases.each_ref().map(|pair| {
        pair.each_ref().map(|(dir, pack, short)| {
            forget_sums(dir);
            let good = fs::read(at(dir, pack)).unwrap();
            if *short {
                fs::write(at(dir, pack), &good[..good.len() - 1]).unwrap();
            } else {
                fs::remove_file(at(dir, pack)).unwrap();
            }
            (look(dir, Look::Quick).len(), fs::read(at(dir, pack)).unwrap() == good)
        })
    });

    // Assert
    assert_eq!(said, [[(1, true); 2]; 3]);
}

#[test]
fn a_list_of_sums_cut_short_counts_as_none() {
    // Arrange
    let dir = installed();
    let sums = at(&dir, "assets/xsm").join(SUMS_FILE);
    let text = fs::read_to_string(&sums).unwrap();
    fs::write(&sums, text.lines().take(2).map(|line| format!("{line}\n")).collect::<String>()).unwrap();

    // Act
    let read = Sums::read(&at(&dir, "assets/xsm"));
    let said = look(&dir, Look::Quick);

    // Assert
    assert!(read.is_none());
    assert!(said.is_empty(), "{said:?}");
    assert!(Sums::read(&at(&dir, "assets/xsm")).is_some_and(|sums| sums.adopted));
}

#[test]
fn a_cancelled_check_keeps_the_packs_and_the_wish_for_a_check() {
    // Arrange
    let root = tempfile::tempdir().unwrap();
    let layout = Layout::new(root.path());
    let dir = installed();
    check_all_next(&layout, "a new version");
    let progress = Progress::default();
    progress.cancel.store(true, Ordering::Relaxed);

    // Act
    before_launch(&layout, dir.path(), 1, &progress);
    let after_cancel = due_file(&layout).exists();
    before_launch(&layout, dir.path(), 1, &Progress::default());

    // Assert
    assert!(PACKS.iter().all(|pack| at(&dir, pack).is_file()));
    assert!(after_cancel);
    assert!(!due_file(&layout).exists());
}

#[test]
fn a_game_that_did_not_end_properly_is_followed_by_a_look_at_every_byte() {
    // Arrange
    let root = tempfile::tempdir().unwrap();
    let layout = Layout::new(root.path());
    let version = layout.version_dir(1);
    fs::create_dir_all(layout.versions()).unwrap();
    fs::rename(installed().keep(), &version).unwrap();
    let pack = version.join(CONTENT_SUBDIR).join(PACKS[0]);
    let good = fs::read(&pack).unwrap();
    spoil(&pack);
    let note = crate::running::slot_inuse_path(&version, 3);
    fs::write(&note, "").unwrap();

    // Act
    before_launch(&layout, &version, 1, &Progress::default());
    let proper_end = fs::read(&pack).unwrap() == good;
    fs::write(&note, "open\n").unwrap();
    before_launch(&layout, &version, 1, &Progress::default());

    // Assert
    assert!(!proper_end);
    assert_eq!(fs::read(&pack).unwrap(), good);
    assert_eq!(fs::read(&note).unwrap(), b"");
}

#[test]
fn packs_are_left_alone_while_a_game_window_runs() {
    // Arrange
    let root = tempfile::tempdir().unwrap();
    let layout = Layout::new(root.path());
    let version = layout.version_dir(1);
    fs::create_dir_all(layout.versions()).unwrap();
    fs::rename(installed().keep(), &version).unwrap();
    let pack = version.join(CONTENT_SUBDIR).join(PACKS[0]);
    fs::remove_file(&pack).unwrap();
    let window = crate::running::hold_in_use(&version).unwrap();

    // Act
    before_launch(&layout, &version, 1, &Progress::default());
    let while_open = pack.exists();
    drop(window);
    before_launch(&layout, &version, 1, &Progress::default());

    // Assert
    assert!(!while_open);
    assert!(pack.is_file());
}
