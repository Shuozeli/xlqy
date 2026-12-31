//! Reports the load states of this frame's map and actor sprites to the
//! map-change timeline (`runtime::map_timeline`).

use bevy::asset::LoadState;
use bevy::prelude::*;

use crate::game_render::{WorldVisual, WorldVisualKey};
use crate::runtime::map_timeline::{self, count, Frame};

/// `PostUpdate` system: observe this frame's map and actor sprites.
pub fn observe_map_change(
    sprites: Query<(&WorldVisualKey, &Sprite), With<WorldVisual>>,
    assets: Res<AssetServer>,
    grid: Res<crate::MapGrid>,
) {
    let map = crate::runtime::inbox::FBS_WORLD
        .lock()
        .unwrap()
        .as_ref()
        .map(|world| world.char.map.clone())
        .unwrap_or_default();
    if map.is_empty() {
        return;
    }
    let mut frame = Frame {
        map_data: grid.loaded_for == map,
        has_objects: !grid.obj_ground.is_empty() || !grid.obj_scene.is_empty(),
        ..Default::default()
    };
    for (key, sprite) in &sprites {
        let key = key.0.as_str();
        let slot = if key.starts_with("map.tile.") || key == "map.full" {
            &mut frame.tiles
        } else if key.starts_with("map.ground.") || key.starts_with("map.scene.") {
            &mut frame.objects
        } else if key.starts_with("actor.")
            && key.ends_with(".sprite")
            && !key.starts_with("actor.player.local.")
        {
            &mut frame.actors
        } else {
            continue;
        };
        count(
            slot,
            matches!(assets.load_state(sprite.image.id()), LoadState::Loaded),
        );
    }
    map_timeline::observe(&map, frame);
}
