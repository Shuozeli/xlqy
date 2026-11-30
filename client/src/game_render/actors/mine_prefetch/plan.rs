use xlqy_core::Sprite;

use crate::game_render::sprite::{frame_geometry, frame_url_with_override};

/// Prepare the exact mining clip independently of herb gathering. This retains
/// textures only; the source server still owns the five-second resource clock.
pub(crate) fn frame_urls(descriptor: &Sprite) -> Vec<String> {
    let Some(clip) = descriptor.actions.iter().find(|clip| clip.name == "采矿") else {
        return Vec::new();
    };
    let directions = frame_geometry(descriptor, Some("采矿")).dirs;
    if !(1..=8).contains(&directions) || !(1..=16).contains(&clip.frames) {
        return Vec::new();
    }
    (0..directions)
        .flat_map(|direction| {
            (0..clip.frames as usize).filter_map(move |frame| {
                frame_url_with_override(descriptor, direction, Some("采矿"), 0.0, Some(frame))
            })
        })
        .collect()
}
