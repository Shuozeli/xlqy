//! Generated per-action first-frame offsets for composited player sprites.
use xlqy_core::world::Sprite;

mod player_overlay_registry {
    include!(concat!(env!("OUT_DIR"), "/player_overlay_registry.rs"));
}

pub(super) fn hydrate_player_overlay_metadata(sprite: &mut Sprite) {
    let Some(variant) = sprite.frame_base.strip_prefix("player/") else {
        return;
    };
    let cloth = sprite
        .extra
        .split('&')
        .find_map(|part| part.strip_prefix("cloth="))
        .and_then(|value| value.parse::<u16>().ok())
        .unwrap_or(1);
    for action in &mut sprite.actions {
        if let Some(offsets) =
            player_overlay_registry::player_action_first_offsets(variant, cloth, &action.name)
        {
            action.first_frame_offset_y_by_direction = offsets.to_vec();
        }
    }
}
