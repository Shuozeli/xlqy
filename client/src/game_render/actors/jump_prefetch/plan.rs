use xlqy_core::{jump::JUMP_ACTION, Sprite};

use crate::game_render::sprite::{frame_geometry, frame_url_with_override};

/// Resolve the on-foot 跳跃 clip in every direction before the first jump.
/// `OnJump` plays it once (10 frames at 80 ms) and the player may jump in
/// any direction, so a cold cache would otherwise show missing poses.
pub(crate) fn frame_urls(descriptor: &Sprite) -> Vec<String> {
    let Some(clip) = descriptor
        .actions
        .iter()
        .find(|clip| clip.name == JUMP_ACTION)
    else {
        return Vec::new();
    };
    let directions = frame_geometry(descriptor, Some(JUMP_ACTION)).dirs;
    if !(1..=8).contains(&directions) || !(1..=16).contains(&clip.frames) {
        return Vec::new();
    }
    (0..directions)
        .flat_map(|direction| {
            (0..clip.frames as usize).filter_map(move |frame| {
                frame_url_with_override(descriptor, direction, Some(JUMP_ACTION), 0.0, Some(frame))
            })
        })
        .collect()
}
