use xlqy_core::Sprite;

use crate::game_render::sprite::{frame_geometry, frame_url_with_override};

/// Resolve the local character's finite spell clip before the first cast.
/// Source casting advances its opening and release tail once; requesting only
/// the currently selected frame loses those poses on a cold browser cache.
/// This prepares textures only, never changes authoritative cast timing.
pub(crate) fn frame_urls(descriptor: &Sprite) -> Vec<String> {
    let Some(clip) = descriptor.actions.iter().find(|clip| clip.name == "法术") else {
        return Vec::new();
    };
    let directions = frame_geometry(descriptor, Some("法术")).dirs;
    if !(1..=8).contains(&directions) || !(1..=16).contains(&clip.frames) {
        return Vec::new();
    }
    (0..directions)
        .flat_map(|direction| {
            (0..clip.frames as usize).filter_map(move |frame| {
                frame_url_with_override(descriptor, direction, Some("法术"), 0.0, Some(frame))
            })
        })
        .collect()
}
