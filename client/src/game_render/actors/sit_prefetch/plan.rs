use xlqy_core::Sprite;

use crate::game_render::sprite::{frame_geometry, frame_url_with_override};

/// Original meditation is one held pose per direction, prepared before Z input.
/// Preserve source timing and identity; never synthesize an animation clip.
pub(crate) fn frame_urls(descriptor: &Sprite) -> Vec<String> {
    let Some(clip) = descriptor.actions.iter().find(|clip| clip.name == "打坐") else {
        return Vec::new();
    };
    let directions = frame_geometry(descriptor, Some("打坐")).dirs;
    if !(1..=8).contains(&directions) || clip.frames != 1 {
        return Vec::new();
    }
    (0..directions)
        .filter_map(|direction| {
            frame_url_with_override(descriptor, direction, Some("打坐"), 0.0, Some(0))
        })
        .collect()
}
