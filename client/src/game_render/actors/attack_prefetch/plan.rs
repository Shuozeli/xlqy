use xlqy_core::Sprite;

use crate::game_render::sprite::{frame_geometry, frame_url_with_override};

/// Retain both source basic-attack clips before the first swing. This prepares
/// textures only; combat retains ownership of input and action timing.
pub(crate) fn frame_urls(descriptor: &Sprite) -> Vec<String> {
    let mut urls = Vec::new();
    for action in ["攻01", "攻02"] {
        let Some(clip) = descriptor.actions.iter().find(|clip| clip.name == action) else {
            continue;
        };
        let directions = frame_geometry(descriptor, Some(action)).dirs;
        if !(1..=8).contains(&directions) || !(1..=16).contains(&clip.frames) {
            continue;
        }
        for direction in 0..directions {
            for frame in 0..clip.frames as usize {
                if let Some(url) =
                    frame_url_with_override(descriptor, direction, Some(action), 0.0, Some(frame))
                {
                    urls.push(url);
                }
            }
        }
    }
    urls
}
