//! sfnt container and the required TrueType tables for the dot font.
use super::outline::UNITS_PER_EM;

pub struct Glyph {
    pub record: Vec<u8>,
    pub advance: u16,
    pub x_min: i16,
    pub points: usize,
    pub contours: usize,
}

fn be16(output: &mut Vec<u8>, values: &[u16]) {
    for value in values {
        output.extend_from_slice(&value.to_be_bytes());
    }
}

fn be32(output: &mut Vec<u8>, values: &[u32]) {
    for value in values {
        output.extend_from_slice(&value.to_be_bytes());
    }
}

fn checksum(table: &[u8]) -> u32 {
    table.chunks(4).fold(0_u32, |sum, chunk| {
        let mut word = [0_u8; 4];
        word[..chunk.len()].copy_from_slice(chunk);
        sum.wrapping_add(u32::from_be_bytes(word))
    })
}

/// `(searchRange, entrySelector, rangeShift)` for `count` items of `size` bytes.
fn binary_search_fields(count: u16, size: u16) -> (u16, u16, u16) {
    let mut selector = 0_u16;
    while (2_u32 << selector) <= u32::from(count) {
        selector += 1;
    }
    let range = (1_u16 << selector) * size;
    (range, selector, count * size - range)
}

/// Format 4 `cmap`: glyph ids follow the sorted codepoints, so every run of
/// consecutive codepoints is one segment with a constant `idDelta`.
fn cmap(codepoints: &[u16]) -> Vec<u8> {
    let mut segments: Vec<(u16, u16, u16)> = Vec::new(); // (start, end, first glyph)
    for (index, &codepoint) in codepoints.iter().enumerate() {
        let glyph = index as u16 + 1;
        match segments.last_mut() {
            Some((start, end, first))
                if u32::from(*end) + 1 == u32::from(codepoint)
                    && u32::from(*first) + u32::from(codepoint - *start) == u32::from(glyph) =>
            {
                *end = codepoint;
            }
            _ => segments.push((codepoint, codepoint, glyph)),
        }
    }
    segments.push((0xFFFF, 0xFFFF, 0)); // required terminator (delta 1 -> glyph 0)
    let count = segments.len() as u16;
    let (range, selector, shift) = binary_search_fields(count, 2);
    let mut subtable = Vec::new();
    be16(
        &mut subtable,
        &[4, 16 + 8 * count, 0, count * 2, range, selector, shift],
    );
    be16(
        &mut subtable,
        &segments.iter().map(|s| s.1).collect::<Vec<_>>(),
    );
    be16(&mut subtable, &[0]);
    be16(
        &mut subtable,
        &segments.iter().map(|s| s.0).collect::<Vec<_>>(),
    );
    let deltas: Vec<u16> = segments
        .iter()
        .map(|&(start, _, first)| first.wrapping_sub(start))
        .collect();
    be16(&mut subtable, &deltas);
    be16(&mut subtable, &vec![0; segments.len()]);
    let mut table = Vec::new();
    be16(&mut table, &[0, 1, 3, 1]);
    be32(&mut table, &[12]);
    table.extend(subtable);
    table
}

fn name() -> Vec<u8> {
    let records = [
        (1_u16, super::FAMILY),
        (2, "Regular"),
        (4, super::FAMILY),
        (6, "XLQYSong12"),
    ];
    let mut strings = Vec::new();
    let mut table = Vec::new();
    be16(
        &mut table,
        &[0, records.len() as u16, 6 + 12 * records.len() as u16],
    );
    for (id, value) in records {
        let encoded: Vec<u8> = value.encode_utf16().flat_map(u16::to_be_bytes).collect();
        be16(
            &mut table,
            &[3, 1, 0x0409, id, encoded.len() as u16, strings.len() as u16],
        );
        strings.extend(encoded);
    }
    table.extend(strings);
    table
}

fn os2(first: u16, last: u16) -> Vec<u8> {
    let em = UNITS_PER_EM;
    let mut table = Vec::new();
    // version, xAvgCharWidth, usWeightClass, usWidthClass, fsType.
    be16(&mut table, &[4, em, 400, 5, 0]);
    // Sub/superscript sizes and offsets, strikeout size and position.
    be16(
        &mut table,
        &[em / 2, em / 2, 0, 0, em / 2, em / 2, 0, em / 2],
    );
    be16(&mut table, &[em / 12, em / 2, 0]); // + sFamilyClass
    table.extend([0_u8; 10]); // panose
    be32(&mut table, &[1, 0x2800_0000, 0, 0]); // Basic Latin, CJK ideographs
    table.extend(*b"XLQY");
    // fsSelection REGULAR | USE_TYPO_METRICS, first/last char, typo metrics.
    be16(&mut table, &[0x00C0, first, last, em, 0, 0, em, 0]);
    be32(&mut table, &[1 << 18, 0]); // code page 936
    be16(&mut table, &[em / 2, em * 3 / 4, 0, 32, 1]);
    table
}

/// The complete font file.
pub fn assemble(glyphs: &[Glyph], codepoints: &[u16]) -> Vec<u8> {
    let count = glyphs.len() as u16;
    let em = UNITS_PER_EM;
    let mut glyf = Vec::new();
    let mut loca = Vec::new();
    let mut hmtx = Vec::new();
    for glyph in glyphs {
        be32(&mut loca, &[glyf.len() as u32]);
        glyf.extend_from_slice(&glyph.record);
        be16(&mut hmtx, &[glyph.advance, glyph.x_min as u16]);
    }
    be32(&mut loca, &[glyf.len() as u32]);
    let max_points = glyphs.iter().map(|glyph| glyph.points).max().unwrap_or(0) as u16;
    let max_contours = glyphs.iter().map(|glyph| glyph.contours).max().unwrap_or(0) as u16;

    let mut head = Vec::new();
    be32(&mut head, &[0x0001_0000, 0x0001_0000, 0, 0x5F0F_3CF5]);
    // flags: baseline y=0, lsb x=0, integer ppem; then unitsPerEm.
    be16(&mut head, &[0x000B, em]);
    be32(&mut head, &[0, 0, 0, 0]); // created / modified
    be16(&mut head, &[0, 0, em, em, 0, 8, 2, 1, 0]);

    let mut hhea = Vec::new();
    be32(&mut hhea, &[0x0001_0000]);
    be16(
        &mut hhea,
        &[em, 0, 0, em, 0, 0, em, 1, 0, 0, 0, 0, 0, 0, 0, count],
    );

    let mut maxp = Vec::new();
    be32(&mut maxp, &[0x0001_0000]);
    be16(&mut maxp, &[count, max_points, max_contours, 0, 0, 2]);
    be16(&mut maxp, &[0; 8]);

    let mut post = Vec::new();
    be32(&mut post, &[0x0003_0000, 0]);
    be16(&mut post, &[0, em / 12]);
    be32(&mut post, &[0, 0, 0, 0, 0]);

    let first = codepoints.first().copied().unwrap_or(0);
    let last = codepoints.last().copied().unwrap_or(0);
    let tables: [(&[u8; 4], Vec<u8>); 10] = [
        (b"OS/2", os2(first, last)),
        (b"cmap", cmap(codepoints)),
        (b"glyf", glyf),
        (b"head", head),
        (b"hhea", hhea),
        (b"hmtx", hmtx),
        (b"loca", loca),
        (b"maxp", maxp),
        (b"name", name()),
        (b"post", post),
    ];

    let (range, selector, shift) = binary_search_fields(tables.len() as u16, 16);
    let mut font = Vec::new();
    be32(&mut font, &[0x0001_0000]);
    be16(&mut font, &[tables.len() as u16, range, selector, shift]);
    let mut offset = 12 + 16 * tables.len();
    let mut head_offset = 0;
    for (tag, table) in &tables {
        if *tag == b"head" {
            head_offset = offset;
        }
        font.extend_from_slice(*tag);
        be32(
            &mut font,
            &[checksum(table), offset as u32, table.len() as u32],
        );
        offset += table.len().div_ceil(4) * 4;
    }
    for (_, table) in &tables {
        font.extend_from_slice(table);
        font.resize(font.len().div_ceil(4) * 4, 0);
    }
    let adjustment = 0xB1B0_AFBA_u32.wrapping_sub(checksum(&font));
    font[head_offset + 8..head_offset + 12].copy_from_slice(&adjustment.to_be_bytes());
    font
}
