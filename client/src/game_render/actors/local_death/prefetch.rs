use xlqy_core::Sprite;

use crate::game_render::sprite::{frame_geometry, frame_url_with_override};

pub(crate) fn is_local_death(id: &str, action: Option<&str>) -> bool {
    id == "player.local" && action == Some("死亡")
}

/// A local death may follow facing changes on the very same server tick.
/// Preload every direction while alive; never speculate beyond a finite clip.
pub(crate) fn frame_urls(descriptor: &Sprite, direction: Option<i64>) -> Vec<String> {
    let Some(clip) = descriptor.actions.iter().find(|clip| clip.name == "死亡") else {
        return Vec::new();
    };
    let directions = frame_geometry(descriptor, Some("死亡")).dirs;
    if !(1..=8).contains(&directions) || !(1..=16).contains(&clip.frames) {
        return Vec::new();
    }
    let start = direction.map_or(0, |value| value.rem_euclid(directions));
    let end = if direction.is_some() {
        start + 1
    } else {
        directions
    };
    (start..end)
        .flat_map(|direction| {
            (0..clip.frames as usize).filter_map(move |frame| {
                frame_url_with_override(descriptor, direction, Some("死亡"), 0.0, Some(frame))
            })
        })
        .collect()
}
