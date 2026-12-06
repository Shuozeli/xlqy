use bevy::prelude::*;
use bevy::sprite::Anchor;

use super::trim::{opaque_bounds, padded, trimmed_sprite, Trim};

fn canvas(width: u32, height: u32, opaque: &[(u32, u32)]) -> Vec<u8> {
    let mut data = vec![0u8; (width * height * 4) as usize];
    for &(x, y) in opaque {
        data[((y * width + x) * 4 + 3) as usize] = 255;
    }
    data
}

/// Where a canvas pixel lands, relative to the sprite's transform, for a
/// sprite of `size` drawn with `anchor` (y up, as Bevy draws it).
fn landing(size: Vec2, anchor: Anchor, pixel: Vec2, image: Vec2) -> Vec2 {
    let top_left = Vec2::new(-(anchor.0.x + 0.5) * size.x, (0.5 - anchor.0.y) * size.y);
    top_left + Vec2::new(pixel.x / image.x * size.x, -pixel.y / image.y * size.y)
}

#[test]
fn opaque_bounds_cover_every_visible_pixel() {
    // Arrange
    let data = canvas(8, 6, &[(2, 1), (5, 4)]);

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
fn a_trimmed_frame_draws_its_pixels_where_the_full_canvas_did() {
    // Arrange: a 660 x 480 canvas, centre point (300, 260), drawn at 1.5x;
    // its visible pixels span (200, 150)..(420, 330).
    let trim = Trim {
        x: 200,
        y: 150,
        width: 220,
        height: 180,
        full_width: 660,
        full_height: 480,
    };
    let full_size = Vec2::new(660.0, 480.0) * 1.5;
    let full_anchor = Anchor(Vec2::new(300.0 / 660.0 - 0.5, 0.5 - 260.0 / 480.0));
    let corner = Vec2::new(420.0, 330.0);

    // Act
    let (size, anchor) = trimmed_sprite(&trim, full_size, full_anchor);

    // Assert
    let before = landing(full_size, full_anchor, corner, Vec2::new(660.0, 480.0));
    let after = landing(
        size,
        anchor,
        corner - Vec2::new(200.0, 150.0),
        Vec2::new(220.0, 180.0),
    );
    assert!(before.distance(after) < 1e-3, "{before} vs {after}");
    assert_eq!(size, Vec2::new(330.0, 270.0));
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
