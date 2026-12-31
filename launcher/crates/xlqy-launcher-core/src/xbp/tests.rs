use super::*;

fn webp(width: usize, height: usize, pixel: impl Fn(usize, usize) -> [u8; 4]) -> Vec<u8> {
    let pixels: Vec<u8> = (0..width * height).flat_map(|at| pixel(at % width, at / width)).collect();
    let mut out = Vec::new();
    image_webp::WebPEncoder::new(&mut out)
        .encode(&pixels, width as u32, height as u32, image_webp::ColorType::Rgba8)
        .unwrap();
    out
}

/// A version whose recipe has the given lines and which has the given WebP files.
fn version(root: &Path, lines: &[&str], files: &[(&str, Vec<u8>)]) {
    let assets = assets(root);
    for (path, bytes) in files {
        let file = assets.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, bytes).unwrap();
    }
    fs::create_dir_all(assets.join("bc")).unwrap();
    fs::write(assets.join(RECIPE), format!("{RECIPE_HEADER}1000\n{}\n", lines.join("\n"))).unwrap();
}

fn make(root: &Path, older: &[PathBuf]) -> Result<XbpReport> {
    make_pictures(root, older, 2, &Progress::default(), &|_| ())
}

const A: &str = "bc/img/a.xbp\t1\t1\tcut\thd/img/a.webp";
const DOT: fn(usize, usize) -> [u8; 4] = |x, y| if (x, y) == (9, 6) { [200, 100, 50, 255] } else { [0; 4] };

fn header(file: &[u8], frame: usize) -> ([u16; 4], [u16; 4], [u32; 2]) {
    let short = |at: usize| u16::from_le_bytes(file[at..at + 2].try_into().unwrap());
    let long = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap());
    let entry = 12 + 16 * frame;
    (
        [4, 6, 8, 10].map(short),
        [0, 2, 4, 6].map(|field| short(entry + field)),
        [8, 12].map(|field| long(entry + field)),
    )
}

#[test]
fn a_frame_is_cut_to_whole_blocks_around_what_is_drawn() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    version(dir.path(), &[A], &[("hd/img/a.webp", webp(20, 12, DOT))]);

    // Act
    let report = make(dir.path(), &[]).unwrap();

    // Assert: one pixel of border, then up to whole blocks; one block of BC7.
    assert_eq!((report.pictures, report.made, report.reused), (1, 1, 0));
    let file = fs::read(assets(dir.path()).join("bc/img/a.xbp")).unwrap();
    let (grid, kept, [start, length]) = header(&file, 0);
    assert_eq!((grid, kept, start), ([1, 1, 20, 12], [8, 5, 4, 4], 0));
    let body = &file[28..];
    assert_eq!(body.len(), length as usize);
    assert_eq!(zstd::bulk::decompress(&body[4..], CHUNK).unwrap().len(), 16);
    assert_eq!(first_missing(dir.path()).unwrap(), None);
}

#[test]
fn a_sheet_in_parts_keeps_its_grid_and_empty_frames_take_nothing() {
    // Arrange: two directions in a file each, two frames across; one is empty.
    let dir = tempfile::tempdir().unwrap();
    let line = "bc/npcs/sheets/a.xbp\t2\t2\tcut\thd/npcs/sheets/a_0.webp\thd/npcs/sheets/a_1.webp";
    let first = webp(16, 8, |x, _| if x < 8 { [9, 9, 9, 255] } else { [0; 4] });
    let second = webp(16, 8, |_, _| [9, 9, 9, 255]);
    version(dir.path(), &[line], &[("hd/npcs/sheets/a_0.webp", first), ("hd/npcs/sheets/a_1.webp", second)]);

    // Act
    make(dir.path(), &[]).unwrap();

    // Assert
    let file = fs::read(assets(dir.path()).join("bc/npcs/sheets/a.xbp")).unwrap();
    assert_eq!(header(&file, 0).0, [2, 2, 8, 8]);
    assert_eq!(header(&file, 0).1, [0, 0, 8, 8]);
    assert_eq!((header(&file, 1).1, header(&file, 1).2[1]), ([0; 4], 0));
    assert_eq!(header(&file, 3).1, [0, 0, 8, 8]);
}

#[test]
fn clear_pixels_take_the_colour_beside_them() {
    // Arrange
    let mut pixels = vec![[0; 4]; 16];
    pixels[0] = [90, 60, 30, 255];
    pixels[15] = [7, 7, 7, 0];

    // Act
    spread_colour(&mut pixels, 4);

    // Assert: the colour goes on, the cover stays.
    assert_eq!(pixels[1], [90, 60, 30, 0]);
    assert_eq!(pixels[15], [90, 60, 30, 0]);
}

#[test]
fn empty_blocks_are_left_out_and_drawn_ones_stay_in_place() {
    // Arrange: three blocks side by side, only the middle one drawn
    let width = 3 * BLOCK;
    let mut pixels = vec![[0u8; 4]; width * BLOCK];
    for y in 0..BLOCK {
        pixels[y * width + BLOCK..][..BLOCK].fill([200, 100, 50, 255]);
    }
    let alone = compress(&[[200, 100, 50, 255]; BLOCK * BLOCK], BLOCK);

    // Act
    let blocks = compress(&pixels, width);

    // Assert
    assert_eq!(blocks[..16], EMPTY_BLOCK);
    assert_eq!(blocks[16..32], alone);
    assert_eq!(blocks[32..], EMPTY_BLOCK);
}

#[test]
fn an_update_takes_unchanged_pictures_from_the_installed_version() {
    // Arrange
    let (old, new) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let b = "bc/img/b.xbp\t1\t1\tcut\thd/img/b.webp";
    let files = |b: u8| {
        [("hd/img/a.webp", webp(20, 12, DOT)), ("hd/img/b.webp", webp(8, 8, move |_, _| [b, 0, 0, 255]))]
    };
    version(old.path(), &[A, b], &files(1));
    make(old.path(), &[]).unwrap();
    version(new.path(), &[A, b], &files(200));

    // Act
    let report = make(new.path(), &[old.path().to_owned()]).unwrap();

    // Assert
    assert_eq!((report.made, report.reused), (1, 1));
    let read = |root: &Path, name: &str| fs::read(assets(root).join(name)).unwrap();
    assert_eq!(read(old.path(), "bc/img/a.xbp"), read(new.path(), "bc/img/a.xbp"));
    assert_ne!(read(old.path(), "bc/img/b.xbp"), read(new.path(), "bc/img/b.xbp"));
}

#[test]
fn a_repair_makes_only_what_is_damaged() {
    // Arrange: same size, other bytes; the check before a launch cannot see that.
    let dir = tempfile::tempdir().unwrap();
    let b = "bc/img/b.xbp\t1\t1\tcut\thd/img/b.webp";
    let file = webp(20, 12, DOT);
    version(dir.path(), &[A, b], &[("hd/img/a.webp", file.clone()), ("hd/img/b.webp", file)]);
    make(dir.path(), &[]).unwrap();
    let damaged = assets(dir.path()).join("bc/img/b.xbp");
    let good = fs::read(&damaged).unwrap();
    let mut bad = good.clone();
    *bad.last_mut().unwrap() ^= 1;
    fs::write(&damaged, bad).unwrap();

    // Act
    let report = make(dir.path(), &[]).unwrap();

    // Assert
    assert_eq!(report.made, 1);
    assert_eq!(fs::read(&damaged).unwrap(), good);
}

#[test]
fn the_launch_check_names_a_missing_picture() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    version(dir.path(), &[A], &[("hd/img/a.webp", webp(20, 12, DOT))]);

    // Act
    let before = first_missing(dir.path()).unwrap();
    make(dir.path(), &[]).unwrap();
    fs::remove_file(assets(dir.path()).join("bc/img/a.xbp")).unwrap();
    let after = first_missing(dir.path()).unwrap();

    // Assert
    assert_eq!(before.as_deref(), Some("bc/img/a.xbp"));
    assert_eq!(after.as_deref(), Some("bc/img/a.xbp"));
}

#[test]
fn a_picture_that_cannot_be_made_fails_the_install() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    version(dir.path(), &[A], &[("hd/img/a.webp", b"no picture".to_vec())]);

    // Act
    let error = make(dir.path(), &[]).unwrap_err();

    // Assert
    assert_eq!(kind_of(&error), Kind::Integrity);
    assert!(!assets(dir.path()).join(INDEX).exists());
}

#[test]
fn a_cancel_stops_without_an_index() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    version(dir.path(), &[A], &[("hd/img/a.webp", webp(20, 12, DOT))]);
    let progress = Progress::default();
    progress.cancel.store(true, Ordering::Relaxed);

    // Act
    let error = make_pictures(dir.path(), &[], 2, &progress, &|_| ()).unwrap_err();

    // Assert
    assert_eq!(kind_of(&error), Kind::Cancelled);
    assert!(!assets(dir.path()).join(INDEX).exists());
}

#[test]
fn a_version_with_ready_pictures_is_left_alone() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(assets(dir.path()).join("bc")).unwrap();

    // Act
    let report = make(dir.path(), &[]).unwrap();

    // Assert
    assert_eq!(report, XbpReport::default());
    assert_eq!(first_missing(dir.path()).unwrap(), None);
}

#[test]
fn a_recipe_cannot_leave_the_picture_folders() {
    // Arrange
    let lines = [
        "bc/../../a.xbp\t1\t1\tcut\thd/a.webp",
        "bc/a.xbp\t1\t1\tcut\t/hd/a.webp",
        "bc/a.xbp\t1\t1\tcut\thd/..\\a.webp",
        "bc/a.xbp\t0\t1\tcut\thd/a.webp",
        "bc/a.xbp\t1\t1\tcut",
    ];

    // Act
    let refused = lines.map(|line| parse_recipe(&format!("{RECIPE_HEADER}1\n{line}\n")).is_err());

    // Assert
    assert_eq!(refused, [true; 5]);
}
