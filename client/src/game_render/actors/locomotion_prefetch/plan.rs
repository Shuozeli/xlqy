use xlqy_core::Sprite;

use crate::game_render::sprite::{frame_geometry, frame_url_with_override};

/// Warm the finite local movement clip before input, including unseen directions.
/// This is texture preparation only: it does not change movement or playback time.
pub(crate) fn frame_urls(descriptor: &Sprite, mounted: bool) -> Vec<String> {
    let action = if mounted { "骑行" } else { "跑步" };
    let Some(clip) = descriptor.actions.iter().find(|clip| clip.name == action) else {
        return Vec::new();
    };
    let directions = frame_geometry(descriptor, Some(action)).dirs;
    // A malformed descriptor must not create an unbounded speculative request set.
    if !(1..=8).contains(&directions) || !(1..=16).contains(&clip.frames) {
        return Vec::new();
    }
    (0..directions)
        .flat_map(|direction| {
            (0..clip.frames as usize).filter_map(move |frame| {
                frame_url_with_override(descriptor, direction, Some(action), 0.0, Some(frame))
            })
        })
        .collect()
}
