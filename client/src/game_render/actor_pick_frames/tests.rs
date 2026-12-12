use bevy::math::{Rect, Vec2};

use super::{frame_offsets, is_actor_atlas_path, visible_region, AlphaBlocks};

/// An RGBA8 canvas with the listed pixels opaque.
fn canvas(width: u32, height: u32, opaque: &[(u32, u32)]) -> Vec<u8> {
    let mut data = vec![0u8; (width * height * 4) as usize];
    for &(x, y) in opaque {
        data[((y * width + x) * 4 + 3) as usize] = 255;
    }
    data
}

#[test]
fn the_alpha_map_finds_a_cells_visible_box() {
    // Arrange: two 40 x 40 cells; the second has pixels at (50, 9)-(69, 30).
    let data = canvas(80, 40, &[(50, 9), (69, 30), (5, 5)]);
    let blocks = AlphaBlocks::from_rgba(&data, 80, 40).unwrap();

    // Act
    let visible = blocks.visible_in(Rect::new(40.0, 0.0, 80.0, 40.0));

    // Assert: whole 4 px blocks around the pixels, inside the cell.
    assert_eq!(visible, Some(Rect::new(48.0, 8.0, 72.0, 32.0)));
}

#[test]
fn a_transparent_cell_has_no_visible_box() {
    // Arrange
    let data = canvas(80, 40, &[(5, 5)]);
    let blocks = AlphaBlocks::from_rgba(&data, 80, 40).unwrap();

    // Act
    let visible = blocks.visible_in(Rect::new(40.0, 0.0, 80.0, 40.0));

    // Assert
    assert_eq!(visible, None);
}

#[test]
fn only_actor_atlases_get_an_alpha_map() {
    // Arrange / Act / Assert
    assert!(is_actor_atlas_path(
        "xlqy://sheet/enemies/00baff85d5a8acab5b70.png"
    ));
    assert!(!is_actor_atlas_path(
        "xlqy://generated/sprite/enemies/a/1/2/80/100/6/4.png"
    ));
}

#[test]
fn an_atlas_cell_without_its_alpha_map_is_not_a_pick_box() {
    // Arrange: a whole 320 x 240 cell would make its transparent margin
    // clickable, so the picker keeps the source's no-frame box instead.
    let cell = Rect::new(0.0, 0.0, 320.0, 240.0);

    // Act
    let atlas = visible_region(cell, true, false, None);
    let cropped = visible_region(cell, false, true, None);

    // Assert
    assert_eq!(atlas, None);
    assert_eq!(cropped, Some(cell));
}

#[test]
fn a_cells_visible_box_is_placed_around_the_feet() {
    // Arrange: a 320 x 240 cell centred at (160, 200) (source CenterX/Y),
    // drawn at 2 render px per source px; visible pixels (130..190, 60..204).
    let scale = 2.0;
    let size = Vec2::new(320.0, 240.0) * scale;
    let anchor = Vec2::new(160.0 / 320.0 - 0.5, 0.5 - 200.0 / 240.0);
    let region = Rect::new(320.0, 0.0, 640.0, 240.0);
    let visible = Rect::new(450.0, 60.0, 510.0, 204.0);

    // Act
    let offsets = frame_offsets(size, anchor, region, visible, scale);

    // Assert: `m_X - CenterX + OffsetX`, `m_Y - CenterY + OffsetY`.
    assert_eq!(
        offsets,
        Some((Vec2::new(-30.0, -140.0), Vec2::new(30.0, 4.0)))
    );
}

#[test]
fn a_cropped_frame_is_its_own_box() {
    // Arrange: a cropped 60 x 120 frame anchored at its bottom centre.
    let size = Vec2::new(60.0, 120.0);
    let region = Rect::new(0.0, 0.0, 60.0, 120.0);

    // Act
    let offsets = frame_offsets(size, Vec2::new(0.0, -0.5), region, region, 1.0);

    // Assert
    assert_eq!(
        offsets,
        Some((Vec2::new(-30.0, -120.0), Vec2::new(30.0, 0.0)))
    );
}
