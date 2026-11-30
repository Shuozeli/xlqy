use xlqy_core::Sprite;

use crate::game_render::sprite::{frame_geometry, frame_url_with_override};

/// Prepare the local gather clip before the source preparation event begins.
/// A cold texture must not leave the standing pose displayed under a gather bar.
/// This changes resource readiness only, never the server's gathering clock.
pub(crate) fn frame_urls(descriptor: &Sprite) -> Vec<String> {
    let Some(clip) = descriptor.actions.iter().find(|clip| clip.name == "采集") else {
        return Vec::new();
    };
    let directions = frame_geometry(descriptor, Some("采集")).dirs;
    if !(1..=8).contains(&directions) || !(1..=16).contains(&clip.frames) {
        return Vec::new();
    }
    (0..directions)
        .flat_map(|direction| {
            (0..clip.frames as usize).filter_map(move |frame| {
                frame_url_with_override(descriptor, direction, Some("采集"), 0.0, Some(frame))
            })
        })
        .collect()
}
