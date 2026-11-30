use crate::game_render::sprite::{frame_geometry, frame_url_with_override};
use xlqy_core::Sprite;

/// Prepare idle frames before a turn or return from an action. Loading only the
/// initial facing leaves other directions cold even when every movement clip is
/// ready. Keep URL identity identical to the actual standing/mounted renderer.
pub(crate) fn frame_urls(descriptor: &Sprite, mounted: bool) -> Vec<String> {
    let action = if mounted { "骑站" } else { "站立" };
    let frames = descriptor
        .actions
        .iter()
        .find(|clip| clip.name == action)
        .map_or(descriptor.frames, |clip| clip.frames);
    let geometry = frame_geometry(descriptor, Some(action));
    if !(1..=8).contains(&geometry.dirs)
        || !(1..=16).contains(&frames)
        || !geometry.fw.is_finite()
        || !geometry.fh.is_finite()
        || geometry.fw < 1.0
        || geometry.fh < 1.0
    {
        return Vec::new();
    }
    (0..geometry.dirs)
        .flat_map(|direction| {
            (0..frames as usize).filter_map(move |frame| {
                frame_url_with_override(descriptor, direction, Some(action), 0.0, Some(frame))
            })
        })
        .collect()
}
