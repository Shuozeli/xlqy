//! Lists the pictures under `assets/hd/`: the enlarged copy of a picture
//! stands there under the picture's own path, mostly as WebP (`hd/ui/x.webp`
//! for `ui/x.png`), so that a player can swap the
//! two (系统设置 界面图片). A package without the folder has only the original
//! pictures and offers no choice. `tools/art_sets.py` makes the folder.
//!
//! An enlarged actor sheet keeps the grid of the original, but each cell is
//! cut to the box that any of its frames draws in; `hd/cells.json` names
//! that box (the copy itself is a WebP): `{"npcs/sheets/<id>.png": {"cell": [w, h], "box": [x, y, w, h]}}`,
//! in pixels of the original. A sheet may also have no WebP, only its block picture. A sheet too large for the client's cache is one
//! file for each direction, `hd/npcs/sheets/<id>_0.webp` and so on.
//!
//! `hd/effects.json` has the memory that each enlarged skill effect takes in
//! the client: `{"skills/<id>": bytes}` for `skills/<id>_f000.png` and so on.
//!
//! `bc/` has the enlarged pictures of the world once more as block pictures
//! (`tools/block_pictures.py`, `package_assets/blocks`): all of them in
//! `bc/full`, those much larger than twice the original also at that size in
//! `bc/twice`.
//! `bc/effects.json` has the memory of each effect in the two sizes. A package
//! without that folder uses the WebP files alone.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

#[path = "picture_size.rs"]
mod picture_size;
use picture_size::{picture_size, HEADER_BYTES};

pub const FOLDER: &str = "hd";
const CELLS: &str = "cells.json";
const EFFECTS: &str = "effects.json";

/// The path of an enlarged actor sheet, the box its cells are cut to, the
/// size of a cut cell in the enlarged sheet and whether each direction has a
/// file of its own, and its files.
type Cell = (String, [u32; 4], [u32; 2], bool, u8);

/// The files of an enlarged picture: a PNG, a WebP, or a WebP and its block
/// pictures in one or both sizes (`runtime_config/art_set.rs`).
const PNG: u8 = 0;
const WEBP: u8 = 1;
const BLOCKS: u8 = 2;
const BLOCK_FOLDER: &str = "bc";
/// The pictures of the world, and one folder of the windows (`FOLDERS` of
/// `tools/block_pictures.py`).
const BLOCK_COPIES: [&str; 6] = [
    "skills/",
    "tiles/",
    "img/",
    "png/source/magic/",
    "ui/click-marker/",
    "ui/character-creation/heroes/",
];

/// Which files the enlarged picture `original` has besides its WebP; `small`
/// and `large` are a frame of the original and of the copy, `grid` the frames.
fn block_files(
    assets: &Path,
    original: &str,
    grid: (u64, u64),
    size: (u64, u64),
) -> Result<u8, String> {
    if !assets.join(BLOCK_FOLDER).is_dir() {
        return Ok(WEBP);
    }
    let file = block_copy(assets, original);
    if block_sizes(&file)? != (grid, size) {
        return Err(format!("{} is not made from the enlarged picture", file.display()));
    }
    Ok(BLOCKS)
}

fn block_copy(assets: &Path, original: &str) -> PathBuf {
    assets.join(BLOCK_FOLDER).join(original).with_extension("xbp")
}

/// The frames across and down of a block picture, and the size of one.
fn block_sizes(file: &Path) -> Result<((u64, u64), (u64, u64)), String> {
    use std::io::Read;
    let mut head = [0; 12];
    std::fs::File::open(file)
        .and_then(|mut open| open.read_exact(&mut head))
        .map_err(|error| format!("{}: {error}", file.display()))?;
    if head[..4] != *b"XBP1" {
        return Err(format!("{} is no block picture", file.display()));
    }
    let side = |at: usize| u64::from(u16::from_le_bytes([head[at], head[at + 1]]));
    Ok(((side(4), side(6)), (side(8), side(10))))
}

/// Width and height of a JPEG from its frame header.
fn jpeg_size(file: &[u8]) -> Option<(u32, u32)> {
    let mut rest = file.strip_prefix(b"\xff\xd8")?;
    loop {
        let [0xff, marker, high, low, ..] = *rest else {
            return None;
        };
        if matches!(marker, 0xc0..=0xc2) {
            let side = |at: usize| Some(u32::from(*rest.get(at)?) << 8 | u32::from(*rest.get(at + 1)?));
            return Some((side(7)?, side(5)?));
        }
        rest = rest.get(2 + usize::from(u16::from_be_bytes([high, low]))..)?;
    }
}

fn size_of(path: &Path) -> Result<(u64, u64), String> {
    use std::io::Read;
    let mut head = [0; HEADER_BYTES];
    std::fs::File::open(path)
        .and_then(|mut file| file.read_exact(&mut head))
        .map_err(|error| format!("{}: {error}", path.display()))?;
    let jpeg = || jpeg_size(&std::fs::read(path).ok()?);
    let (width, height) = picture_size(&head)
        .or_else(jpeg)
        .ok_or_else(|| format!("{} is no PNG, WebP or JPEG picture", path.display()))?;
    Ok((width.into(), height.into()))
}

/// Whether one size is the other enlarged; a side may be rounded to a pixel.
fn same_shape(small: (u64, u64), large: (u64, u64)) -> bool {
    (small.0 * large.1).abs_diff(small.1 * large.0) <= small.0.max(small.1)
}

fn collect(folder: &Path, prefix: &str, found: &mut Vec<String>) -> Result<(), String> {
    let entries =
        std::fs::read_dir(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| error.to_string())?;
        let name = entry.file_name().into_string().map_err(|name| format!("{name:?}"))?;
        if name.starts_with('.') || (prefix.is_empty() && (name == CELLS || name == EFFECTS)) {
            continue;
        }
        let path = format!("{prefix}{name}");
        if entry.path().is_dir() {
            collect(&entry.path(), &format!("{path}/"), found)?;
        } else {
            found.push(path);
        }
    }
    Ok(())
}

/// Where the enlarged WebP of an original is.
fn webp_copy(assets: &Path, original: &str) -> PathBuf {
    assets.join(FOLDER).join(original).with_extension("webp")
}

/// The enlarged file of one direction of a sheet.
fn direction_copy(assets: &Path, original: &str, direction: u64) -> PathBuf {
    let whole = webp_copy(assets, original);
    let name = whole.file_stem().and_then(|name| name.to_str()).unwrap_or_default();
    whole.with_file_name(format!("{name}_{direction}.webp"))
}

/// The enlarged files of a sheet with `rows` directions.
fn sheet_files(assets: &Path, original: &str, rows: u64) -> (Vec<PathBuf>, bool) {
    let whole = webp_copy(assets, original);
    if whole.is_file() {
        return (vec![whole], false);
    }
    ((0..rows).map(|row| direction_copy(assets, original, row)).collect(), true)
}

fn numbers<const N: usize>(entry: &serde_json::Value, key: &str) -> Option<[u32; N]> {
    let list: Vec<u32> = serde_json::from_value(entry.get(key)?.clone()).ok()?;
    list.try_into().ok()
}

/// The enlarged actor sheets, sorted; each must have the grid of its
/// original and cells of the shape of their box.
fn cells(assets: &Path, files: &mut HashSet<PathBuf>) -> Result<Vec<Cell>, String> {
    let file = assets.join(FOLDER).join(CELLS);
    if !file.is_file() {
        return Ok(Vec::new());
    }
    let text = std::fs::read_to_string(&file).map_err(|error| format!("{CELLS}: {error}"))?;
    let entries: BTreeMap<String, serde_json::Value> =
        serde_json::from_str(&text).map_err(|error| format!("{CELLS}: {error}"))?;
    let mut found = Vec::new();
    for (path, entry) in entries {
        let (Some([cell_width, cell_height]), Some([x, y, width, height])) =
            (numbers::<2>(&entry, "cell"), numbers::<4>(&entry, "box"))
        else {
            return Err(format!("{CELLS}: {path} needs a cell and a box"));
        };
        if width == 0 || height == 0 || x + width > cell_width || y + height > cell_height {
            return Err(format!("{CELLS}: the box of {path} is not inside its cell"));
        }
        let original = size_of(&assets.join(&path))?;
        let grid = (original.0 / u64::from(cell_width), original.1 / u64::from(cell_height));
        let (mut copies, mut split) = sheet_files(assets, &path, grid.1);
        let mut large = (0, 0);
        // A redrawn sheet may be there as a block picture only.
        let blocks = block_copy(assets, &path);
        if !copies.iter().any(|copy| copy.is_file()) && blocks.is_file() {
            let ((across, down), cell) = block_sizes(&blocks)?;
            large = (across * cell.0, down * cell.1);
            (copies, split) = (Vec::new(), false);
        }
        for copy in copies {
            let size = size_of(&copy)?;
            if large.0 != 0 && (large.0 != size.0 || large.1 % size.1 != 0) {
                return Err(format!("{CELLS}: the directions of {path} have different sizes"));
            }
            large = (size.0, large.1 + size.1);
            files.insert(copy);
        }
        let whole = grid.0 > 0
            && grid.1 > 0
            && original.0 % u64::from(cell_width) == 0
            && original.1 % u64::from(cell_height) == 0
            && large.0 % grid.0 == 0
            && large.1 % grid.1 == 0;
        if !whole
            || !same_shape((width.into(), height.into()), (large.0 / grid.0, large.1 / grid.1))
        {
            return Err(format!("{CELLS}: {path} is not the grid of its original"));
        }
        let cell = [(large.0 / grid.0) as u32, (large.1 / grid.1) as u32];
        let blocks =
            block_files(
                assets,
                &path,
                grid,
                (cell[0].into(), cell[1].into()),
            )?;
        found.push((path, [x, y, width, height], cell, split, blocks));
    }
    Ok(found)
}

/// An original with an enlarged copy and the files of that copy.
type Copy = (String, u8);

/// The original of a WebP copy, a PNG or a JPEG.
fn original_of(assets: &Path, name: &str) -> String {
    let jpeg = format!("{name}.jpg");
    if assets.join(&jpeg).is_file() {
        jpeg
    } else {
        format!("{name}.png")
    }
}

/// Player and mount frames are put together from several sheets, so the copies
/// of all of them have one scale (`frames/layers.rs`).
const LAYERS: [(&str, u64, u64); 2] = [("player/", 2, 1), ("mounts/", 5, 4)];
const AURAS: &str = "player/effects/";
const DIRECTIONS: u64 = 8;

/// The enlarged sheets of players and mounts, sorted, each with its files.
fn layers(
    assets: &Path,
    files: &mut HashSet<PathBuf>,
) -> Result<Vec<(String, Vec<String>)>, String> {
    let mut found = BTreeMap::new();
    for (folder, times, of) in LAYERS {
        let mut copies = Vec::new();
        let root = assets.join(FOLDER).join(folder);
        if root.is_dir() {
            collect(&root, folder, &mut copies)?;
        }
        for copy in copies.iter().filter(|copy| !copy.starts_with(AURAS)) {
            let name = copy.strip_suffix(".webp").ok_or(format!("{copy} is no WebP"))?;
            let whole = assets.join(format!("{name}.png")).is_file();
            let sheet = name.rsplit_once('_').filter(|_| !whole).map_or(name, |(sheet, _)| sheet);
            let original = format!("{sheet}.png");
            if found.contains_key(&original) {
                continue;
            }
            let (parts, split) = sheet_files(assets, &original, DIRECTIONS);
            let small = size_of(&assets.join(&original))?;
            let rows = if split { DIRECTIONS } else { 1 };
            let mut names = Vec::new();
            for part in parts {
                let large = size_of(&part)?;
                // The height of a cell is rounded to a pixel.
                let height = (large.1 * rows * of).abs_diff(small.1 * times);
                if large.0 * of != small.0 * times
                    || height * 2 > DIRECTIONS * of
                    || large.1 * rows % DIRECTIONS != 0
                {
                    return Err(format!("{} has not {times}/{of} the size", part.display()));
                }
                let name = part.strip_prefix(assets).map_err(|error| error.to_string())?;
                names.push(name.to_string_lossy().replace('\\', "/"));
                files.insert(part);
            }
            found.insert(original, names);
        }
    }
    Ok(found.into_iter().collect())
}

/// The memory of each enlarged effect, sorted; every enlarged effect has one.
fn effects(assets: &Path, copies: &[Copy]) -> Result<Vec<(String, [u32; 2])>, String> {
    let sizes = effect_sizes(&assets.join(FOLDER))?;
    let blocks = effect_sizes(&assets.join(BLOCK_FOLDER))?;
    let frames = copies.iter().filter(|(path, _)| path.starts_with("skills/"));
    for effect in frames.filter_map(|(path, _)| Some(path.rsplit_once("_f")?.0)) {
        if !sizes.contains_key(effect) {
            return Err(format!("{EFFECTS} has no size for {effect}"));
        }
        if assets.join(BLOCK_FOLDER).is_dir() && !blocks.contains_key(effect) {
            return Err(format!("{BLOCK_FOLDER}/{EFFECTS} has no size for {effect}"));
        }
    }
    let number = |value: &serde_json::Value| u32::try_from(value.as_u64()?).ok();
    let mut found = Vec::new();
    for (effect, webp) in sizes {
        let all = number(&webp).and_then(|webp| match blocks.get(&effect) {
            Some(blocks) => Some([webp, number(blocks)?]),
            None => Some([webp; 2]),
        });
        found.push((effect.clone(), all.ok_or(format!("{EFFECTS}: {effect} has no sizes"))?));
    }
    Ok(found)
}

/// The numbers of `effects.json` in `folder`; none without the file.
fn effect_sizes(folder: &Path) -> Result<BTreeMap<String, serde_json::Value>, String> {
    let file = folder.join(EFFECTS);
    if !file.is_file() {
        return Ok(BTreeMap::new());
    }
    let text = std::fs::read_to_string(&file).map_err(|error| format!("{EFFECTS}: {error}"))?;
    serde_json::from_str(&text).map_err(|error| format!("{EFFECTS}: {error}"))
}

/// The other pictures with an enlarged copy, sorted; each copy must have the
/// shape of its original.
fn list(assets: &Path, sheets: &HashSet<PathBuf>) -> Result<Vec<Copy>, String> {
    let folder = assets.join(FOLDER);
    let mut copies = Vec::new();
    if folder.is_dir() {
        collect(&folder, "", &mut copies)?;
    }
    let mut found = Vec::new();
    for copy in copies {
        let file = folder.join(&copy);
        if sheets.contains(&file) {
            continue;
        }
        let (path, webp) = match copy.strip_suffix(".webp") {
            Some(name) => (original_of(assets, name), true),
            None => (copy, false),
        };
        let (small, large) = (size_of(&assets.join(&path))?, size_of(&file)?);
        if !same_shape(small, large) {
            return Err(format!("{path}: {large:?} is not the shape of the original {small:?}"));
        }
        let blocks = webp && BLOCK_COPIES.iter().any(|folder| path.starts_with(folder));
        let files = match (webp, blocks) {
            (_, true) => block_files(assets, &path, (1, 1), large)?,
            (true, false) => WEBP,
            (false, false) => PNG,
        };
        found.push((path, files));
    }
    found.sort_unstable();
    match found.windows(2).find(|pair| pair[0].0 == pair[1].0) {
        Some(twice) => Err(format!("{} has two enlarged copies", twice[0].0)),
        None => Ok(found),
    }
}

pub fn write_list(assets: &Path, out: &Path, layers_out: &Path) {
    for folder in [FOLDER, BLOCK_FOLDER] {
        println!("cargo:rerun-if-changed={}", assets.join(folder).display());
    }
    let mut files = HashSet::new();
    let (paths, sheets, effects, layers) = cells(assets, &mut files)
        .and_then(|sheets| {
            let layers = layers(assets, &mut files)?;
            let paths = list(assets, &files)?;
            let effects = effects(assets, &paths)?;
            Ok((paths, sheets, effects, layers))
        })
        .unwrap_or_else(|error| panic!("invalid enlarged art: {error}"));
    let source = format!(
        "static ENLARGED: &[(&str, u8)] = &{paths:?};\nstatic EFFECTS: &[(&str, [u32; 2])] = &{effects:?};\nstatic CELLS: &[(&str, [u32; 4], [u32; 2], bool, u8)] = &{sheets:?};\n"
    );
    let mut layer_source = String::from("static LAYERS: &[(&str, Files)] = &[\n");
    for (sheet, files) in layers {
        layer_source += &format!("({sheet:?}, &{files:?}),\n");
    }
    layer_source += "];\n";
    for (out, source) in [(out, source), (layers_out, layer_source)] {
        std::fs::write(out, source)
            .unwrap_or_else(|error| panic!("failed to write {}: {error}", out.display()));
    }
}
