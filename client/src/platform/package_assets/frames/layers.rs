//! Enlarged copies (界面图片 高清) of the sheets that player and mount frames
//! are put together from. All sheets of one frame have the same scale:
//! `tools/enlarge_layers.py` makes them, `build_support/enlarged_art.rs`
//! checks the sizes.

/// A player layer has this many times the pixels of the original each way.
pub(super) const PLAYER: u32 = 2;
/// Mount and rider canvases are `MOUNT.0 / MOUNT.1` times the original.
pub(super) const MOUNT: (u32, u32) = (5, 4);

/// The enlarged files of a sheet: one, or one for each direction.
type Files = &'static [&'static str];

#[cfg(not(feature = "godot_host"))]
include!(concat!(env!("OUT_DIR"), "/enlarged_layers.rs"));
/// The phone client has only the original pictures.
#[cfg(feature = "godot_host")]
static LAYERS: &[(&str, Files)] = &[];

/// The enlarged copy of a declared sheet.
pub(super) fn copy_of(sheet: &str) -> Option<Files> {
    let path = sheet.strip_prefix("/static/").unwrap_or(sheet);
    let found = LAYERS
        .binary_search_by(|(original, _)| (*original).cmp(path))
        .ok()?;
    Some(LAYERS[found].1)
}

/// The file with the cells of `direction` and the row they are in.
pub(super) fn of_direction(files: Files, direction: u32) -> Option<(&'static str, u32)> {
    match files {
        [whole] => Some((whole, direction)),
        parts => Some((parts.get(usize::try_from(direction).ok()?)?, 0)),
    }
}

/// A length of the original in pixels of an enlarged mount canvas.
pub(super) fn mount_pixels(original: i64) -> i64 {
    let (times, of) = (i64::from(MOUNT.0), i64::from(MOUNT.1));
    (original * times + of / 2).div_euclid(of)
}

#[cfg(all(test, not(feature = "godot_host")))]
mod tests {
    use super::*;

    #[test]
    fn a_direction_is_a_row_of_the_whole_sheet_or_a_file_of_its_own() {
        // Arrange
        const WHOLE: Files = &["a.webp"];
        const PARTS: Files = &["a_0.webp", "a_1.webp"];

        // Act
        let found = [
            of_direction(WHOLE, 1),
            of_direction(PARTS, 1),
            of_direction(PARTS, 2),
        ];

        // Assert
        assert_eq!(found, [Some(("a.webp", 1)), Some(("a_1.webp", 0)), None]);
    }

    #[test]
    fn a_mount_canvas_is_a_quarter_larger_to_the_nearest_pixel() {
        // Act
        let lengths = [320, 159, 0, -5].map(mount_pixels);

        // Assert
        assert_eq!(lengths, [400, 199, 0, -6]);
    }

    #[test]
    fn an_undeclared_sheet_has_no_enlarged_copy() {
        // Act
        let copy = copy_of("/static/player/none.png");

        // Assert
        assert_eq!(copy, None);
    }
}
