//! Build-time TrueType font generated from the original `KmDotFont` data
//! (`\face\font\song12.fon`, loaded by GameClient Main.cpp:76).
//!
//! The source client drew every string — window text, edit boxes, chat,
//! overhead names — through `GpDotFont->DrawText`: 12 px dots for GB2312
//! cells and the left half of row 0xA9 for ASCII at a 6 px advance. egui and
//! Bevy only take outline fonts, so `build.rs` converts the dot table into
//! a pixel-outline TTF that both render with the original glyph shapes.
//! std-only: compiled into `build.rs` and into this crate's tests.

pub mod outline;
mod tables;

/// Family name of the generated font (Bevy `FontSource::Family`).
pub const FAMILY: &str = "XLQY Song12";

/// `KmDotFont::Load` header magic.
const MAGIC: u32 = 0xAABB_AABB;

fn bitmap_from_ascii(rows: &[&str; outline::CELL]) -> outline::Bitmap {
    let mut dots = [[false; outline::CELL]; outline::CELL];
    for (row, line) in rows.iter().enumerate() {
        for (column, ch) in line.bytes().enumerate().take(outline::CELL) {
            dots[row][column] = ch == b'#';
        }
    }
    dots
}

/// Pixel-grid fallback glyphs for UI symbols missing from `song12.fon`
/// (and from `cjk-symbols.otf` / `cjk.ttf`, since `bevy_egui` omits egui's
/// default fonts). Includes egui's password mask `•` (U+2022), minus signs
/// `−`/`–`, checkmarks `✓`/`✔`, tree/dropdown arrows `▸`/`▾`/`▴`/`◂`/`▶`,
/// and English i18n brackets `⟦`/`⟧`. Only added if `song12.fon` lacks the
/// codepoint, so original source glyphs are never overwritten.
fn supplemental_glyphs() -> Vec<(u32, u8, outline::Bitmap)> {
    let defs: &[(u32, u8, [&str; 12])] = &[
        // • U+2022 BULLET (egui TextEdit::password(true) mask char)
        (0x2022, 6, [
            "............",
            "............",
            "............",
            "............",
            "..##........",
            ".####.......",
            ".####.......",
            "..##........",
            "............",
            "............",
            "............",
            "............",
        ]),
        // – U+2013 EN DASH
        (0x2013, 6, [
            "............",
            "............",
            "............",
            "............",
            "............",
            ".####.......",
            "............",
            "............",
            "............",
            "............",
            "............",
            "............",
        ]),
        // − U+2212 MINUS SIGN
        (0x2212, 6, [
            "............",
            "............",
            "............",
            "............",
            "............",
            ".####.......",
            "............",
            "............",
            "............",
            "............",
            "............",
            "............",
        ]),
        // ✓ U+2713 CHECK MARK (login checkboxes & status indicators)
        (0x2713, 10, [
            "............",
            "............",
            "........#...",
            ".......##...",
            "......##....",
            ".#...##.....",
            ".##.##......",
            "..###.......",
            "...#........",
            "............",
            "............",
            "............",
        ]),
        // ✔ U+2714 HEAVY CHECK MARK
        (0x2714, 10, [
            "............",
            "........##..",
            ".......###..",
            "......##....",
            ".##..##.....",
            ".#####......",
            "..###.......",
            "...#........",
            "............",
            "............",
            "............",
            "............",
        ]),
        // ✕ U+2715 MULTIPLICATION X
        (0x2715, 10, [
            "............",
            "............",
            ".#.....#....",
            "..#...#.....",
            "...#.#......",
            "....#.......",
            "...#.#......",
            "..#...#.....",
            ".#.....#....",
            "............",
            "............",
            "............",
        ]),
        // ✖ U+2716 HEAVY MULTIPLICATION X
        (0x2716, 10, [
            "............",
            "............",
            ".##...##....",
            "..##.##.....",
            "...###......",
            "...###......",
            "..##.##.....",
            ".##...##....",
            "............",
            "............",
            "............",
            "............",
        ]),
        // ▴ U+25B4 BLACK UP-POINTING SMALL TRIANGLE
        (0x25B4, 8, [
            "............",
            "............",
            "............",
            "...#........",
            "..###.......",
            ".#####......",
            "#######.....",
            "............",
            "............",
            "............",
            "............",
            "............",
        ]),
        // ▶ U+25B6 BLACK RIGHT-POINTING TRIANGLE
        (0x25B6, 10, [
            "............",
            "..#.........",
            "..##........",
            "..###.......",
            "..####......",
            "..#####.....",
            "..####......",
            "..###.......",
            "..##........",
            "..#.........",
            "............",
            "............",
        ]),
        // ▸ U+25B8 BLACK RIGHT-POINTING SMALL TRIANGLE (task tree collapsed)
        (0x25B8, 8, [
            "............",
            "............",
            "..#.........",
            "..##........",
            "..###.......",
            "..####......",
            "..###.......",
            "..##........",
            "..#.........",
            "............",
            "............",
            "............",
        ]),
        // ▾ U+25BE BLACK DOWN-POINTING SMALL TRIANGLE (dropdowns & task tree expanded)
        (0x25BE, 8, [
            "............",
            "............",
            "............",
            "............",
            "#######.....",
            ".#####......",
            "..###.......",
            "...#........",
            "............",
            "............",
            "............",
            "............",
        ]),
        // ◂ U+25C2 BLACK LEFT-POINTING SMALL TRIANGLE
        (0x25C2, 8, [
            "............",
            "............",
            ".....#......",
            "....##......",
            "...###......",
            "..####......",
            "...###......",
            "....##......",
            ".....#......",
            "............",
            "............",
            "............",
        ]),
        // ⟦ U+27E6 MATHEMATICAL LEFT WHITE SQUARE BRACKET (EN i18n)
        (0x27E6, 8, [
            "............",
            ".#####......",
            ".#..#.......",
            ".#..#.......",
            ".#..#.......",
            ".#..#.......",
            ".#..#.......",
            ".#..#.......",
            ".#..#.......",
            ".#####......",
            "............",
            "............",
        ]),
        // ⟧ U+27E7 MATHEMATICAL RIGHT WHITE SQUARE BRACKET (EN i18n)
        (0x27E7, 8, [
            "............",
            ".#####......",
            "..#..#......",
            "..#..#......",
            "..#..#......",
            "..#..#......",
            "..#..#......",
            "..#..#......",
            "..#..#......",
            ".#####......",
            "............",
            "............",
        ]),
        // ⧉ U+29C9 TWO JOINED SQUARES
        (0x29C9, 10, [
            "............",
            "...######...",
            "...#....#...",
            ".######.#...",
            ".#....#.#...",
            ".#....###...",
            ".#....#.....",
            ".#....#.....",
            ".######.....",
            "............",
            "............",
            "............",
        ]),
        // ⛔ U+26D4 NO ENTRY
        (0x26D4, 12, [
            "............",
            "...######...",
            "..#......#..",
            ".#........#.",
            ".#........#.",
            ".#.######.#.",
            ".#.######.#.",
            ".#........#.",
            ".#........#.",
            "..#......#..",
            "...######...",
            "............",
        ]),
        // ⌘ U+2318 PLACE OF INTEREST SIGN
        (0x2318, 12, [
            "............",
            "..##....##..",
            ".#..#..#..#.",
            "..########..",
            "....#..#....",
            "....#..#....",
            "..########..",
            ".#..#..#..#.",
            "..##....##..",
            "............",
            "............",
            "............",
        ]),
    ];
    defs.iter()
        .map(|(cp, adv, rows)| (*cp, *adv, bitmap_from_ascii(rows)))
        .collect()
}

/// A TrueType font for every `(codepoint, font_index, advance_px)` glyph of
/// the CP936 registry, drawn from the `song12.fon` dot table.
pub fn build(fon: &[u8], glyphs: &[(u32, u16, u8)]) -> Result<Vec<u8>, String> {
    let header = fon
        .get(..4)
        .map(|bytes| u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
        .ok_or("song12.fon is empty")?;
    if header != MAGIC {
        return Err(format!("song12.fon header {header:#x} is not {MAGIC:#x}"));
    }
    let table = &fon[4..];
    let mut sorted: Vec<(u32, u16, u8)> = glyphs.to_vec();
    sorted.sort_by_key(|glyph| glyph.0);
    sorted.dedup_by_key(|glyph| glyph.0);

    enum Source {
        Fon(u16),
        Supplemental(outline::Bitmap),
    }

    let mut combined: Vec<(u32, u8, Source)> = sorted
        .iter()
        .map(|&(cp, font_index, advance)| (cp, advance, Source::Fon(font_index)))
        .collect();
    for (cp, advance, dots) in supplemental_glyphs() {
        if sorted.binary_search_by_key(&cp, |g| g.0).is_err() {
            combined.push((cp, advance, Source::Supplemental(dots)));
        }
    }
    combined.sort_by_key(|entry| entry.0);

    // Glyph 0 is `.notdef` (blank, full cell); glyph N + 1 is `combined[N]`.
    let mut records = vec![tables::Glyph {
        record: Vec::new(),
        advance: outline::UNITS_PER_EM,
        x_min: 0,
        points: 0,
        contours: 0,
    }];
    for (codepoint, advance, source) in &combined {
        if *codepoint > 0xFFFF {
            return Err(format!("U+{codepoint:X} is outside the BMP"));
        }
        let dots = match source {
            Source::Fon(font_index) => {
                let start = usize::from(*font_index) * outline::GLYPH_BYTES;
                let bytes = table
                    .get(start..start + outline::GLYPH_BYTES)
                    .ok_or_else(|| format!("font index {font_index} is outside song12.fon"))?;
                outline::bitmap(bytes)
            }
            Source::Supplemental(dots) => *dots,
        };
        let rectangles = outline::rectangles(&dots);
        let (record, x_min, points) = outline::glyf_record(&rectangles);
        records.push(tables::Glyph {
            record,
            advance: u16::from(*advance) * outline::UNITS_PER_PIXEL as u16,
            x_min,
            points,
            contours: rectangles.len(),
        });
    }
    let codepoints: Vec<u16> = combined.iter().map(|entry| entry.0 as u16).collect();
    Ok(tables::assemble(&records, &codepoints))
}

#[cfg(test)]
mod tests;
