//! 界面图片: the original pictures or their enlarged copies. Both are in the
//! package, the enlarged ones under `assets/hd/` with the original's path,
//! mostly as `.webp`
//! (`build_support/enlarged_art.rs`). Every view keeps asking for the
//! original; the address is changed here, where pictures are loaded.
//!
//! The enlarged pictures of the world are also there as block pictures
//! (`package_assets::blocks`), which take a quarter of the graphics memory.
//! A graphics card that cannot read BC7 gets them unpacked (`frame_image_loader`),
//! so a release needs no second copy of them (`tools/release_art.py`).
//! The windows, except for the large heroes of the character creation, use the
//! WebP files. Every picture is loaded in its full size (owner, 2026-12-23):
//! there is no smaller copy.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};

use xlqy_core::system_settings::ArtSet;

use super::memo::Memo;

include!(concat!(env!("OUT_DIR"), "/enlarged_art.rs"));

static ENLARGED_SHOWN: AtomicBool = AtomicBool::new(false);
static BLOCKS_READ: AtomicBool = AtomicBool::new(false);

/// The files of an enlarged picture (`build_support/enlarged_art.rs`).
const WEBP: u8 = 1;
const BLOCKS: u8 = 2;

/// Which pictures of the world are loaded now; other ones are loaded when
/// this changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Look {
    pub set: ArtSet,
    /// Block pictures instead of WebP files.
    pub blocks: bool,
}

/// The graphics card reads BC7 blocks.
pub(crate) fn read_blocks(can: bool) {
    BLOCKS_READ.store(can, Ordering::Relaxed);
}

/// Whether blocks go to the graphics card as they are; until that is known
/// they are unpacked, which every card can show.
pub(crate) fn blocks_read() -> bool {
    BLOCKS_READ.load(Ordering::Relaxed)
}

pub(crate) fn look() -> Look {
    let set = shown();
    Look { set, blocks: set == ArtSet::Enlarged }
}

/// Whether this package has enlarged pictures at all.
pub(crate) fn offered() -> bool {
    !ENLARGED.is_empty() || !CELLS.is_empty()
}

/// How the cells of an enlarged actor sheet are cut.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CutCell {
    /// The part of the original's cell that is kept: x, y, width, height.
    pub kept: [u32; 4],
    /// Width and height of a cell in the enlarged sheet.
    pub size: [u32; 2],
    /// Whether each direction is a file of its own.
    pub split: bool,
    /// `WEBP` or `BLOCKS`.
    pub(crate) files: u8,
}

impl CutCell {
    /// Whether the frames are loaded as block pictures instead of the sheet.
    pub(crate) fn blocks(&self, look: Look) -> bool {
        look.blocks && self.files >= BLOCKS
    }
}

/// The cut of the enlarged copy of an actor sheet (`npcs/sheets/<id>.png`);
/// `None` when `set` shows the original or there is no such copy.
pub(crate) fn enlarged_cell(sheet: &str, set: ArtSet) -> Option<CutCell> {
    if set == ArtSet::Original {
        return None;
    }
    let found = CELLS.binary_search_by(|(path, ..)| (*path).cmp(sheet)).ok()?;
    let (_, kept, size, split, files) = CELLS[found];
    Some(CutCell { kept, size, split, files })
}

/// Sheets with an enlarged copy, for tests that need a real one.
#[cfg(test)]
pub(crate) fn enlarged_sheets() -> impl Iterator<Item = &'static str> {
    CELLS.iter().map(|(path, ..)| *path)
}

pub(crate) fn shown() -> ArtSet {
    if ENLARGED_SHOWN.load(Ordering::Relaxed) {
        ArtSet::Enlarged
    } else {
        ArtSet::Original
    }
}

/// Show `set` from now on; true when that is a change.
pub(crate) fn show(set: ArtSet) -> bool {
    let enlarged = set == ArtSet::Enlarged;
    ENLARGED_SHOWN.swap(enlarged, Ordering::Relaxed) != enlarged
}

/// Where the enlarged copy of the picture at `address` is; `None` when `set`
/// shows the original or there is no such copy.
pub(crate) fn enlarged(address: &str, set: ArtSet) -> Option<String> {
    copy_at(address, Look { set, blocks: false })
}

/// Addresses kept with their copies: more than all pictures of one screen.
const KNOWN_COPIES: usize = 8_192;

thread_local! {
    /// The answers of `find_copy`, as WebP and as blocks.
    static COPIES: RefCell<[Memo<Option<String>>; 2]> =
        RefCell::new([(); 2].map(|()| Memo::new(KNOWN_COPIES)));
}

fn copy_at(address: &str, look: Look) -> Option<String> {
    if look.set == ArtSet::Original {
        return None;
    }
    COPIES.with(|copies| {
        copies.borrow_mut()[usize::from(look.blocks)]
            .get_or(address.as_bytes(), || find_copy(address, look))
    })
}

fn find_copy(address: &str, look: Look) -> Option<String> {
    let (root, path) = match address.strip_prefix("xlqy://asset/") {
        Some(id) => ("xlqy://static/assets/", crate::package_assets::registry_path(id)?),
        None => address.split_at(address.find("assets/")? + "assets/".len()),
    };
    let found = ENLARGED.binary_search_by(|(original, ..)| (*original).cmp(path)).ok()?;
    let (original, files) = ENLARGED[found];
    Some(format!("{root}{}", copy_of(original, files, look.blocks)))
}

/// At most this much memory for a picture of the map with `pixels` in the
/// original: an enlarged one has up to four times the width and the height, a
/// block picture one byte for each pixel instead of four (`packed`: the card
/// reads the blocks).
pub(crate) fn map_picture_bytes(pixels: u64, look: Look, packed: bool) -> u64 {
    pixels
        * match look {
            Look { set: ArtSet::Original, .. } => 4,
            Look { blocks: true, .. } if packed => 16,
            _ => 64,
        }
}

/// The memory of the enlarged effects that `frames` are of; `None` when any of
/// them has no enlarged copy.
pub(crate) fn effect_bytes(frames: &[String]) -> Option<usize> {
    let mut effects = std::collections::BTreeSet::new();
    for frame in frames {
        let path = &frame[frame.find("assets/")? + "assets/".len()..];
        effects.insert(path.rsplit_once("_f")?.0);
    }
    let sizes = effects.into_iter().map(|effect| {
        let found = EFFECTS.binary_search_by(|(name, _)| (*name).cmp(effect)).ok()?;
        let [webp, blocks] = EFFECTS[found].1;
        Some(if look().blocks && blocks_read() { blocks } else { webp } as usize)
    });
    sizes.sum()
}

/// The pictures that the windows draw from blocks (`screen_ui/block_textures.rs`).
const WINDOW_BLOCKS: &str = "ui/character-creation/heroes/";

/// Where the blocks of the window picture at `address` are, whichever set is
/// shown; `None` when it has none.
pub(crate) fn window_blocks(address: &str) -> Option<String> {
    address.contains(WINDOW_BLOCKS).then_some(())?;
    copy_at(address, Look { set: ArtSet::Enlarged, blocks: true })
        .filter(|copy| copy.ends_with(crate::package_assets::blocks::EXTENSION))
}

/// The path of the enlarged copy in the package.
fn copy_of(original: &str, files: u8, blocks: bool) -> String {
    if let Some(name) = original.strip_suffix(".png").filter(|_| blocks && files >= BLOCKS) {
        use crate::package_assets::blocks::{EXTENSION, FOLDER};
        return format!("{FOLDER}{name}.{EXTENSION}");
    }
    match original.strip_suffix(".png").or_else(|| original.strip_suffix(".jpg")) {
        Some(name) if files >= WEBP => format!("hd/{name}.webp"),
        _ => format!("hd/{original}"),
    }
}

/// The address to load for the world picture at `address` now.
pub(crate) fn address(address: String) -> String {
    copy_at(&address, look()).unwrap_or(address)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PANEL: &str = "ui/items/panel-inventory_f000.png";

    #[test]
    fn the_enlarged_copy_is_beside_the_original_at_every_origin() {
        // Arrange
        let origins = ["xlqy://static/assets/", "http://host.example/assets/"];

        // Act
        let found = origins.map(|root| enlarged(&format!("{root}{PANEL}"), ArtSet::Enlarged));

        // Assert
        let copy = PANEL.replace(".png", ".webp");
        let expected = origins.map(|root| offered().then(|| format!("{root}hd/{copy}")));
        assert_eq!(found, expected);
    }

    #[test]
    fn an_item_named_by_its_id_has_its_enlarged_picture() {
        // Arrange
        let (id, path) = crate::package_assets::PACKAGE_ASSET_ENTRIES
            .iter()
            .find(|(_, path)| path.starts_with("items/"))
            .expect("an item picture");

        // Act
        let found = enlarged(&format!("xlqy://asset/{id}"), ArtSet::Enlarged);

        // Assert
        let copy = path.replace(".png", ".webp");
        let expected = offered().then(|| format!("xlqy://static/assets/hd/{copy}"));
        assert_eq!(found, expected);
    }

    #[test]
    fn a_copy_that_is_no_webp_keeps_its_name() {
        // Act
        let copies = [("tiles/a/1.png", WEBP), ("tiles/a/2.png", 0), ("maps/a.jpg", WEBP)]
            .map(|(original, files)| copy_of(original, files, false));

        // Assert
        assert_eq!(copies, ["hd/tiles/a/1.webp", "hd/tiles/a/2.png", "hd/maps/a.webp"]);
    }

    #[test]
    fn a_world_picture_is_loaded_as_blocks_where_the_card_reads_them() {
        // Act
        let paths = [false, true].map(|look| [WEBP, BLOCKS].map(|files| copy_of("img/a.png", files, look)));

        // Assert
        let (webp, blocks) = ("hd/img/a.webp", "bc/img/a.xbp");
        assert_eq!(paths, [[webp, webp], [webp, blocks]]);
    }

    #[test]
    fn a_cut_actor_sheet_is_used_only_with_the_enlarged_set() {
        // Arrange
        let sheets: Vec<_> = enlarged_sheets().collect();

        // Act
        let found = |set| sheets.iter().filter(|sheet| enlarged_cell(sheet, set).is_some()).count();
        let (original, large) = (found(ArtSet::Original), found(ArtSet::Enlarged));

        // Assert
        assert_eq!((original, large), (0, sheets.len()));
        assert_eq!(enlarged_cell("npcs/sheets/none.png", ArtSet::Enlarged), None);
    }

    #[test]
    fn the_original_and_pictures_without_a_copy_keep_their_address() {
        // Arrange
        let panel = format!("xlqy://static/assets/{PANEL}");
        let others = [
            "xlqy://static/assets/tiles/x/0001_f000.png",
            "xlqy://static/assets/hd/ui/items/panel-inventory_f000.webp",
            "xlqy://sheet/npcs/0c3b.png",
            "bytes://xlqy/v3/inv-icons/eq_ring.png",
        ];

        // Act
        let original = enlarged(&panel, ArtSet::Original);
        let without = others.map(|address| enlarged(address, ArtSet::Enlarged));

        // Assert
        assert_eq!(original, None);
        assert_eq!(without, [None, None, None, None]);
    }

    #[test]
    fn every_enlarged_picture_is_larger_or_another_drawing_of_the_same_shape() {
        // Arrange
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
        let size = |path: String| image::image_dimensions(assets.join(path)).unwrap();

        // Act
        let wrong: Vec<_> = ENLARGED
            .iter()
            .filter(|entry| {
                let (small, large) = (size(entry.0.to_owned()), size(copy_of(entry.0, entry.1, false)));
                let across = u64::from(small.0) * u64::from(large.1);
                let down = u64::from(small.1) * u64::from(large.0);
                large.0 < small.0 || across.abs_diff(down) > small.0.max(small.1).into()
            })
            .collect();

        // Assert
        assert!(wrong.is_empty(), "{wrong:?}");
    }
}
