use bevy::prelude::{Assets, Image, Sprite};
use serde::Serialize;

/// Coordinates are pixels within the decoded texture, not screen coordinates.
#[derive(Debug, PartialEq, Serialize)]
pub(in crate::game_render) struct Report {
    /// [left, top, right, bottom] from the Sprite actually submitted to Bevy.
    pub rect: Option<[f32; 4]>,
    /// [width, height] from the decoded Bevy Image, if present in Assets<Image>.
    pub texture_size: Option<[u32; 2]>,
    /// None means there is no crop, or the texture has not decoded yet.
    pub rect_in_bounds: Option<bool>,
}

pub(in crate::game_render) fn observe(sprite: &Sprite, images: &Assets<Image>) -> Report {
    let texture_size = images.get(sprite.image.id()).map(|image| {
        let size = image.texture_descriptor.size;
        [size.width, size.height]
    });
    from_parts(
        sprite
            .rect
            .map(|rect| [rect.min.x, rect.min.y, rect.max.x, rect.max.y]),
        texture_size,
    )
}

pub(super) fn from_parts(rect: Option<[f32; 4]>, texture_size: Option<[u32; 2]>) -> Report {
    let rect_in_bounds =
        rect.zip(texture_size)
            .map(|([left, top, right, bottom], [width, height])| {
                left.is_finite()
                    && top.is_finite()
                    && right.is_finite()
                    && bottom.is_finite()
                    && left >= 0.0
                    && top >= 0.0
                    && right > left
                    && bottom > top
                    && right <= width as f32
                    && bottom <= height as f32
            });
    Report {
        rect,
        texture_size,
        rect_in_bounds,
    }
}
