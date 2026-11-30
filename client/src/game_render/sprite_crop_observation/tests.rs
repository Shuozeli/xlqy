use super::model::{from_parts, observe};
use bevy::prelude::{Assets, Image, Rect, Sprite, Vec2};

#[test]
fn observes_actual_sprite_rect_and_decoded_image_dimensions() {
    // Arrange
    let mut images = Assets::<Image>::default();
    let mut image = Image::default();
    image.texture_descriptor.size.width = 400;
    image.texture_descriptor.size.height = 200;
    let sprite = Sprite {
        image: images.add(image),
        rect: Some(Rect::from_corners(
            Vec2::new(80.0, 50.0),
            Vec2::new(120.0, 100.0),
        )),
        ..Default::default()
    };

    // Act
    let report = observe(&sprite, &images);

    // Assert
    assert_eq!(report.rect, Some([80.0, 50.0, 120.0, 100.0]));
    assert_eq!(report.texture_size, Some([400, 200]));
    assert_eq!(report.rect_in_bounds, Some(true));
    assert_eq!(
        serde_json::to_value(&report).unwrap(),
        serde_json::json!({
            "rect": [80.0, 50.0, 120.0, 100.0],
            "texture_size": [400, 200],
            "rect_in_bounds": true,
        })
    );
}

#[test]
fn missing_decoded_image_cannot_prove_crop_is_in_bounds() {
    // Arrange
    let sprite = Sprite {
        rect: Some(Rect::from_corners(Vec2::ZERO, Vec2::new(40.0, 50.0))),
        ..Default::default()
    };

    // Act
    let report = observe(&sprite, &Assets::<Image>::default());

    // Assert
    assert_eq!(report.rect, Some([0.0, 0.0, 40.0, 50.0]));
    assert_eq!(report.texture_size, None);
    assert_eq!(report.rect_in_bounds, None);
}

#[test]
fn no_crop_is_not_reported_as_verified_atlas_crop() {
    // Arrange
    let input = (None, Some([400, 200]));

    // Act
    let report = from_parts(input.0, input.1);

    // Assert
    assert_eq!(report.rect, None);
    assert_eq!(report.texture_size, Some([400, 200]));
    assert_eq!(report.rect_in_bounds, None);
}

#[test]
fn out_of_bounds_and_invalid_rectangles_fail_closed() {
    // Arrange
    let rects = [
        [-1.0, 0.0, 40.0, 50.0],
        [80.0, 50.0, 120.0, 201.0],
        [80.0, 50.0, 80.0, 100.0],
        [f32::NAN, 50.0, 120.0, 100.0],
    ];

    // Act
    let reports = rects.map(|rect| from_parts(Some(rect), Some([400, 200])));

    // Assert
    assert!(reports
        .iter()
        .all(|report| report.rect_in_bounds == Some(false)));
}
