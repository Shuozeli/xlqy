use bevy::math::{Rect, Vec2};

use super::geometry::{authored_now, cropped, Crop, Placement};

/// Where texel `(tx, ty)` of a texture lands relative to the sprite's
/// transform (y up), for a sprite submitted as `placement`.
fn landing(placement: &Placement, texture: Vec2, texel: Vec2) -> Vec2 {
    let region = placement
        .rect
        .unwrap_or(Rect::new(0.0, 0.0, texture.x, texture.y));
    let size = placement.size.unwrap_or(region.size());
    let top_left = Vec2::new(
        -(placement.anchor.x + 0.5) * size.x,
        (0.5 - placement.anchor.y) * size.y,
    );
    top_left
        + Vec2::new(
            (texel.x - region.min.x) / region.width() * size.x,
            -(texel.y - region.min.y) / region.height() * size.y,
        )
}

fn effect_crop() -> Crop {
    // A 660 x 480 effect canvas whose visible pixels sit in (200, 150)..(420, 330).
    Crop {
        x: 200,
        y: 150,
        width: 220,
        height: 180,
        full_width: 660,
        full_height: 480,
    }
}

#[test]
fn a_cropped_frame_draws_its_pixels_where_the_full_canvas_did() {
    // Arrange: centre point (300, 260), drawn at 1.5x.
    let crop = effect_crop();
    let authored = Placement {
        size: Some(Vec2::new(660.0, 480.0) * 1.5),
        anchor: Vec2::new(300.0 / 660.0 - 0.5, 0.5 - 260.0 / 480.0),
        rect: None,
    };

    // Act
    let submitted = cropped(&crop, &authored);

    // Assert: both corners of the kept box land where they did.
    let kept = Vec2::new(220.0, 180.0);
    for texel in [Vec2::new(200.0, 150.0), Vec2::new(420.0, 330.0)] {
        let before = landing(&authored, Vec2::new(660.0, 480.0), texel);
        let after = landing(&submitted, kept, texel - Vec2::new(200.0, 150.0));
        assert!(
            before.distance(after) < 1e-3,
            "{texel}: {before} vs {after}"
        );
    }
    assert_eq!(
        (submitted.size, submitted.rect),
        (Some(Vec2::new(330.0, 270.0)), None)
    );
}

#[test]
fn an_enlarged_copy_lands_where_the_original_does() {
    // Arrange: the same frame, and its copy with twice the pixels.
    let crop = effect_crop();
    let double = Crop {
        x: crop.x * 2,
        y: crop.y * 2,
        width: crop.width * 2,
        height: crop.height * 2,
        full_width: crop.full_width * 2,
        full_height: crop.full_height * 2,
    };
    let authored = Placement {
        size: Some(Vec2::new(660.0, 480.0) * 1.5),
        anchor: Vec2::new(0.1, -0.2),
        rect: None,
    };

    // Act
    let (original, enlarged) = (cropped(&crop, &authored), cropped(&double, &authored));

    // Assert
    assert_eq!(original, enlarged);
}

#[test]
fn a_frame_without_custom_size_keeps_its_pixel_size() {
    // Arrange: no custom size, centred anchor.
    let crop = effect_crop();
    let authored = Placement {
        size: None,
        anchor: Vec2::ZERO,
        rect: None,
    };

    // Act
    let submitted = cropped(&crop, &authored);

    // Assert
    let texel = Vec2::new(250.0, 200.0);
    let before = landing(&authored, Vec2::new(660.0, 480.0), texel);
    let after = landing(
        &submitted,
        Vec2::new(220.0, 180.0),
        texel - Vec2::new(200.0, 150.0),
    );
    assert!(before.distance(after) < 1e-3, "{before} vs {after}");
    assert_eq!(submitted.size, Some(Vec2::new(220.0, 180.0)));
}

#[test]
fn a_source_rect_keeps_only_its_visible_part() {
    // Arrange: a rect that overlaps the kept box on its right half.
    let crop = effect_crop();
    let authored = Placement {
        size: Some(Vec2::new(200.0, 200.0)),
        anchor: Vec2::new(0.25, -0.1),
        rect: Some(Rect::new(300.0, 100.0, 500.0, 300.0)),
    };

    // Act
    let submitted = cropped(&crop, &authored);

    // Assert: the visible part is (300, 150)..(420, 300), in kept-texture pixels.
    assert_eq!(submitted.rect, Some(Rect::new(100.0, 0.0, 220.0, 150.0)));
    let texel = Vec2::new(410.0, 290.0);
    let before = landing(&authored, Vec2::new(660.0, 480.0), texel);
    let after = landing(
        &submitted,
        Vec2::new(220.0, 180.0),
        texel - Vec2::new(200.0, 150.0),
    );
    assert!(before.distance(after) < 1e-3, "{before} vs {after}");
}

#[test]
fn a_source_rect_outside_the_kept_box_draws_nothing() {
    // Arrange
    let crop = effect_crop();
    let authored = Placement {
        size: None,
        anchor: Vec2::ZERO,
        rect: Some(Rect::new(0.0, 0.0, 100.0, 100.0)),
    };

    // Act
    let submitted = cropped(&crop, &authored);

    // Assert
    assert_eq!(submitted.size, Some(Vec2::ZERO));
}

#[test]
fn untouched_fields_keep_their_source_values_and_rewritten_ones_win() {
    // Arrange: the site rewrote the size, but left the anchor as submitted.
    let authored = Placement {
        size: Some(Vec2::splat(660.0)),
        anchor: Vec2::new(0.1, 0.2),
        rect: None,
    };
    let submitted = Placement {
        size: Some(Vec2::splat(220.0)),
        anchor: Vec2::new(-0.3, 0.4),
        rect: None,
    };
    let current = Placement {
        size: Some(Vec2::splat(500.0)),
        anchor: submitted.anchor,
        rect: None,
    };

    // Act
    let now = authored_now(&current, &authored, &submitted);

    // Assert
    assert_eq!(
        now,
        Placement {
            size: Some(Vec2::splat(500.0)),
            anchor: authored.anchor,
            rect: None
        }
    );
}
