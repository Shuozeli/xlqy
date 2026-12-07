//! Shared PNG scanline access for the packaged frame renderers.
//!
//! Packaged sheets are RGBA, indexed (any bit depth) or grayscale. The
//! decoder expands them to 8-bit RGBA or 8-bit grayscale+alpha (e.g. the
//! player shadow layers); both are copied out as RGBA, like the server's old
//! `image`-crate decoder. Interlaced PNGs are refused: rows must stream.

use std::io::Cursor;

use png::{BitDepth, ColorType, Transformations};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Layout {
    Rgba,
    GrayAlpha,
}

impl Layout {
    fn channels(self) -> usize {
        match self {
            Self::Rgba => 4,
            Self::GrayAlpha => 2,
        }
    }
}

pub(super) fn open(source: &[u8]) -> Result<(png::Reader<Cursor<&[u8]>>, Layout), String> {
    let mut decoder = png::Decoder::new(Cursor::new(source));
    decoder.set_transformations(Transformations::ALPHA | Transformations::STRIP_16);
    let reader = decoder.read_info().map_err(|error| error.to_string())?;
    if reader.info().interlaced {
        return Err("interlaced PNG sheets are not supported".into());
    }
    let layout = match reader.output_color_type() {
        (ColorType::Rgba, BitDepth::Eight) => Layout::Rgba,
        (ColorType::GrayscaleAlpha, BitDepth::Eight) => Layout::GrayAlpha,
        other => return Err(format!("unsupported PNG output format {other:?}")),
    };
    Ok((reader, layout))
}

/// Copy `width` pixels starting at pixel `x` of one decoded row into `out`
/// (exactly `width * 4` RGBA bytes).
pub(super) fn copy_rgba(
    layout: Layout,
    row: &[u8],
    x: usize,
    width: usize,
    out: &mut [u8],
) -> Result<(), String> {
    let channels = layout.channels();
    let source = row
        .get(x * channels..(x + width) * channels)
        .ok_or_else(|| "PNG row shorter than the requested frame".to_string())?;
    match layout {
        Layout::Rgba => out.copy_from_slice(source),
        Layout::GrayAlpha => {
            for (pixel, target) in source.chunks_exact(2).zip(out.chunks_exact_mut(4)) {
                target.copy_from_slice(&[pixel[0], pixel[0], pixel[0], pixel[1]]);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode(
        color: ColorType,
        depth: BitDepth,
        width: u32,
        data: &[u8],
        palette: Option<&[u8]>,
    ) -> Vec<u8> {
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut bytes, width, 1);
            encoder.set_color(color);
            encoder.set_depth(depth);
            if let Some(palette) = palette {
                encoder.set_palette(palette.to_vec());
            }
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(data).unwrap();
        }
        bytes
    }

    fn first_row_rgba(png: &[u8], x: usize, width: usize) -> Vec<u8> {
        let (mut reader, layout) = open(png).unwrap();
        let row = reader.next_row().unwrap().unwrap();
        let mut out = vec![0; width * 4];
        copy_rgba(layout, row.data(), x, width, &mut out).unwrap();
        out
    }

    #[test]
    fn grayscale_alpha_shadow_layer_expands_to_rgba() {
        // Arrange
        let png = encode(
            ColorType::GrayscaleAlpha,
            BitDepth::Eight,
            2,
            &[10, 200, 30, 0],
            None,
        );

        // Act
        let rgba = first_row_rgba(&png, 0, 2);

        // Assert
        assert_eq!(rgba, vec![10, 10, 10, 200, 30, 30, 30, 0]);
    }

    #[test]
    fn two_bit_indexed_layer_expands_to_rgba() {
        // Arrange: pixels 0,1,2,3 in one byte; palette entries are distinct.
        let palette = [0, 0, 0, 10, 20, 30, 40, 50, 60, 70, 80, 90];
        let png = encode(
            ColorType::Indexed,
            BitDepth::Two,
            4,
            &[0b00_01_10_11],
            Some(&palette),
        );

        // Act
        let rgba = first_row_rgba(&png, 1, 2);

        // Assert
        assert_eq!(rgba, vec![10, 20, 30, 255, 40, 50, 60, 255]);
    }

    #[test]
    fn rgba_row_copies_the_requested_window() {
        // Arrange
        let png = encode(
            ColorType::Rgba,
            BitDepth::Eight,
            2,
            &[1, 2, 3, 4, 5, 6, 7, 8],
            None,
        );

        // Act
        let rgba = first_row_rgba(&png, 1, 1);

        // Assert
        assert_eq!(rgba, vec![5, 6, 7, 8]);
    }

    #[cfg(not(feature = "godot_host"))]
    #[test]
    fn packaged_player_shadow_layers_decode() {
        // Arrange: the two non-RGBA formats found in assets/player.
        let root =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets/player/mage-female");
        for name in ["emote-20-shadow.png", "emote-26-shadow.png"] {
            let png = std::fs::read(root.join(name)).expect("packaged shadow layer");

            // Act
            let (mut reader, layout) = open(&png).expect(name);
            let width = reader.info().width as usize;
            let row = reader.next_row().unwrap().unwrap();
            let mut out = vec![0; width * 4];
            let copied = copy_rgba(layout, row.data(), 0, width, &mut out);

            // Assert
            assert!(copied.is_ok(), "{name}: {copied:?}");
        }
    }
}
