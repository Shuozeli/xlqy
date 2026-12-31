//! The colours a video keeps: brightness for every pixel, colour for every
//! two by two of them (NV12, BT.709, the range of television). Done here by
//! several threads, so the encoder gets 40% of the bytes and keeps up.

const THREADS: usize = 4;

/// `pixels` is RGBA, `width` and the height are even.
pub(super) fn to_nv12(pixels: &[u8], width: usize, output: &mut Vec<u8>) {
    let height = pixels.len() / 4 / width;
    output.resize(width * height * 3 / 2, 0);
    let (bright, colour) = output.split_at_mut(width * height);
    // Two rows at a time are one row of colour.
    let pairs = (height / 2).div_ceil(THREADS);
    std::thread::scope(|scope| {
        let parts = pixels
            .chunks(pairs * width * 8)
            .zip(bright.chunks_mut(pairs * width * 2))
            .zip(colour.chunks_mut(pairs * width));
        for ((pixels, bright), colour) in parts {
            scope.spawn(move || convert(pixels, width, bright, colour));
        }
    });
}

fn convert(pixels: &[u8], width: usize, bright: &mut [u8], colour: &mut [u8]) {
    for (pixel, bright) in pixels.chunks_exact(4).zip(bright) {
        let [r, g, b] = [0, 1, 2].map(|at| u32::from(pixel[at]));
        *bright = (16 + ((47 * r + 157 * g + 16 * b + 128) >> 8)) as u8;
    }
    let rows = pixels.chunks_exact(width * 8).zip(colour.chunks_exact_mut(width));
    for (rows, colour) in rows {
        let (upper, lower) = rows.split_at(width * 4);
        let squares = upper.chunks_exact(8).zip(lower.chunks_exact(8));
        for ((upper, lower), colour) in squares.zip(colour.chunks_exact_mut(2)) {
            let sum = |at: usize| {
                i32::from(upper[at]) + i32::from(upper[at + 4]) + i32::from(lower[at]) + i32::from(lower[at + 4])
            };
            let (r, g, b) = (sum(0), sum(1), sum(2));
            colour[0] = (128 + ((-26 * r - 86 * g + 112 * b + 512) >> 10)) as u8;
            colour[1] = (128 + ((112 * r - 102 * g - 10 * b + 512) >> 10)) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn black_white_and_red_have_their_television_values() {
        // Arrange: ten rows, so that the threads get unequal parts.
        let picture = |colour: [u8; 4]| colour.repeat(4 * 10);

        // Act
        let shown = [[0, 0, 0, 255], [255, 255, 255, 255], [255, 0, 0, 255]].map(|colour| {
            let mut output = Vec::new();
            to_nv12(&picture(colour), 4, &mut output);
            assert_eq!(output.len(), 4 * 10 * 3 / 2);
            assert!(output[..40].iter().all(|bright| *bright == output[0]));
            assert!(output[40..].chunks(2).all(|pair| pair == &output[40..42]));
            [output[0], output[40], output[41]]
        });

        // Assert
        assert_eq!(shown[0], [16, 128, 128]);
        assert_eq!(shown[1], [235, 128, 128]);
        assert_eq!(shown[2], [63, 102, 240]);
    }
}
