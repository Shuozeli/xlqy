use super::bounds::{copy_area, opaque_bounds, padded};

fn canvas(width: u32, height: u32, opaque: &[(u32, u32)]) -> Vec<u8> {
    let mut data = vec![0u8; (width * height * 4) as usize];
    for &(x, y) in opaque {
        let at = ((y * width + x) * 4) as usize;
        data[at..at + 4].copy_from_slice(&[x as u8, y as u8, 7, 255]);
    }
    data
}

#[test]
fn opaque_bounds_cover_every_visible_pixel() {
    // Arrange
    let data = canvas(8, 6, &[(2, 1), (5, 4), (3, 2)]);

    // Act
    let bounds = opaque_bounds(&data, 8, 6);

    // Assert
    assert_eq!(bounds, Some((2, 1, 4, 4)));
}

#[test]
fn a_fully_transparent_frame_has_no_bounds() {
    // Arrange
    let data = canvas(4, 4, &[]);

    // Act
    let bounds = opaque_bounds(&data, 4, 4);

    // Assert
    assert_eq!(bounds, None);
}

#[test]
fn faint_alpha_counts_as_visible() {
    // Arrange: alpha 1 still blends into the scene.
    let mut data = canvas(4, 4, &[]);
    data[(2 * 4 + 3) * 4 + 3] = 1;

    // Act
    let bounds = opaque_bounds(&data, 4, 4);

    // Assert
    assert_eq!(bounds, Some((3, 2, 1, 1)));
}

#[test]
fn padding_keeps_one_transparent_pixel_inside_the_canvas() {
    // Arrange: one box in the middle, one touching the top-left corner.
    let (middle, corner) = ((2, 1, 4, 4), (0, 0, 3, 2));

    // Act
    let (grown, clamped) = (padded(middle, 8, 6), padded(corner, 8, 6));

    // Assert
    assert_eq!((grown, clamped), ((1, 0, 6, 6), (0, 0, 4, 3)));
}

#[test]
fn copy_area_keeps_the_pixels_of_the_box_row_by_row() {
    // Arrange
    let data = canvas(5, 4, &[(1, 1), (3, 2)]);

    // Act
    let kept = copy_area(&data, 5, (1, 1, 3, 2));

    // Assert: 3 x 2 pixels, the visible ones at their box positions.
    assert_eq!(kept.len(), 3 * 2 * 4);
    assert_eq!(&kept[0..4], &[1, 1, 7, 255]);
    assert_eq!(&kept[(3 + 2) * 4..(3 + 2) * 4 + 4], &[3, 2, 7, 255]);
}
