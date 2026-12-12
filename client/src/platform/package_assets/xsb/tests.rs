use std::sync::Arc;

use super::*;
use crate::package_assets::frames::DecodedSheet;

/// A pack in the launcher's format (`xlqy-launcher-core` `xsb::encode_pack`).
fn encode(members: &[(&str, &[u8])]) -> Vec<u8> {
    let mut table = PACK_MAGIC.to_vec();
    let mut data = Vec::new();
    table.extend_from_slice(&(members.len() as u32).to_le_bytes());
    for (path, bytes) in members {
        table.extend_from_slice(&(path.len() as u16).to_le_bytes());
        table.extend_from_slice(path.as_bytes());
        table.extend_from_slice(&(data.len() as u32).to_le_bytes());
        table.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        data.extend_from_slice(bytes);
    }
    table.extend_from_slice(&data);
    table
}

/// An RGBA PNG with opaque, half-transparent and fully transparent pixels.
fn sample_png() -> Vec<u8> {
    let (width, height) = (5u32, 3u32);
    let pixels: Vec<u8> = (0..width * height)
        .flat_map(|i| {
            [
                (i * 37) as u8,
                (i * 91) as u8,
                (255 - i * 11) as u8,
                [255, 128, 0, 1][i as usize % 4],
            ]
        })
        .collect();
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&pixels)
            .unwrap();
    }
    out
}

#[test]
fn listed_files_map_to_their_pack() {
    // Arrange
    let text = format!(
        "{LIST_HEADER}\npack skill-icons.xsb\nskills/a_icon.png\npack ui.xsb\nui/hud/图.png\n"
    );

    // Act
    let list = XsbList::parse(&text).unwrap();

    // Assert
    assert_eq!((list.len(), list.packs()), (2, 2));
    assert_eq!(
        list.pack_of("skills/a_icon.png").map(|p| &**p),
        Some("xsb/skill-icons.xsb")
    );
    assert_eq!(
        list.pack_of("ui/hud/图.png").map(|p| &**p),
        Some("xsb/ui.xsb")
    );
    assert_eq!(list.pack_of("ui/other.png"), None);
}

#[test]
fn a_list_of_another_format_is_ignored() {
    // Arrange
    let texts = ["xlqy-xsb 2\npack a.xsb\nui/a.png\n", "", "pack a.xsb\n"];

    // Act
    let parsed: Vec<_> = texts.iter().map(|text| XsbList::parse(text)).collect();

    // Assert
    assert!(parsed.iter().all(Option::is_none));
}

#[test]
fn unsafe_pack_names_and_member_paths_are_skipped() {
    // Arrange
    let text = format!(
        "{LIST_HEADER}\nui/orphan.png\npack ../evil.xsb\nui/a.png\npack ok.xsb\n../x.png\n/abs.png\nxsb/ok.xsb\nui//b.png\nui/c.png\n"
    );

    // Act
    let list = XsbList::parse(&text).unwrap();

    // Assert
    assert_eq!(list.len(), 1);
    assert!(list.pack_of("ui/c.png").is_some());
}

#[test]
fn pack_members_are_the_stored_bytes() {
    // Arrange
    let bytes = encode(&[
        ("ui/a.png", b"first"),
        ("ui/b.png", b""),
        ("skills/c_icon.png", b"third"),
    ]);

    // Act
    let pack = XsbPack::parse(Arc::new(bytes)).unwrap();

    // Assert
    assert_eq!(pack.len(), 3);
    assert_eq!(pack.member("ui/a.png"), Some(&b"first"[..]));
    assert_eq!(pack.member("ui/b.png"), Some(&b""[..]));
    assert_eq!(pack.member("skills/c_icon.png"), Some(&b"third"[..]));
    assert_eq!(pack.member("ui/none.png"), None);
}

#[test]
fn malformed_packs_are_rejected() {
    // Arrange
    let good = encode(&[("ui/a.png", b"first")]);
    let mut bad_magic = good.clone();
    bad_magic[0] = b'Y';
    let mut out_of_range = good.clone();
    let len_at = 4 + 4 + 2 + "ui/a.png".len() + 4;
    out_of_range[len_at] = 200;
    let inputs = [
        good[..good.len() - 1].to_vec(),
        bad_magic,
        out_of_range,
        b"XSB1".to_vec(),
        Vec::new(),
    ];

    // Act
    let answers: Vec<bool> = inputs
        .into_iter()
        .map(|bytes| XsbPack::parse(Arc::new(bytes)).is_err())
        .collect();

    // Assert
    assert_eq!(answers, [true; 5]);
}

#[test]
fn a_packed_image_decodes_to_the_same_pixels_as_the_loose_file() {
    // Arrange
    let png = sample_png();
    let pack = XsbPack::parse(Arc::new(encode(&[("ui/sample.png", &png)]))).unwrap();

    // Act
    let packed = DecodedSheet::decode(pack.member("ui/sample.png").unwrap())
        .unwrap()
        .into_rgba();
    let loose = DecodedSheet::decode(&png).unwrap().into_rgba();

    // Assert
    assert_eq!(packed, loose);
}
