//! When each part of a new map appeared after a map change: the server's
//! enter, the typed map frame, the first and all visible ground tiles, the
//! visible map objects, the minimap, and the first and all visible actors.
//!
//! A cheap per-frame observation (no scene serialization) published through
//! `window.xlqy_map_timeline()` for the map-change performance runs
//! (docs/desktop-smoothness.md). Times are page milliseconds
//! (`performance.now()`), so a controller compares them with its own clock.

use std::sync::Mutex;

use bevy::asset::LoadState;
use bevy::prelude::*;
use serde::Serialize;

use crate::game_render::{WorldVisual, WorldVisualKey};

/// The milestones of one map change, in page milliseconds.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Timeline {
    pub map: String,
    /// The local character's map changed (the server's enter).
    pub enter_ms: Option<f64>,
    pub map_data_ms: Option<f64>,
    pub first_tile_ms: Option<f64>,
    pub tiles_ms: Option<f64>,
    pub objects_ms: Option<f64>,
    pub minimap_ms: Option<f64>,
    pub first_actor_ms: Option<f64>,
    pub actors_ms: Option<f64>,
    /// The last time a visible actor was still loading.
    pub last_actor_loading_ms: Option<f64>,
    /// Reading and decoding the typed map frame (`map_frame`), milliseconds.
    pub map_frame_fetch_ms: Option<f64>,
    pub map_frame_decode_ms: Option<f64>,
}

/// The last typed map frame read: (map, fetch ms, decode ms). Kept apart
/// because the frame may arrive before the server's enter.
static MAP_FRAME: Mutex<Option<(String, f64, f64)>> = Mutex::new(None);

/// The typed frame of `map` took `fetch_ms` to read and `decode_ms` to decode.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn record_map_frame(map: &str, fetch_ms: f64, decode_ms: f64) {
    *MAP_FRAME.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some((map.to_owned(), fetch_ms, decode_ms));
}

static TIMELINE: Mutex<Option<Timeline>> = Mutex::new(None);

fn timeline() -> std::sync::MutexGuard<'static, Option<Timeline>> {
    TIMELINE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Page milliseconds (`performance.now()` in the browser).
pub fn now_ms() -> f64 {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|window| window.performance())
            .map_or(0.0, |performance| performance.now())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        START.get_or_init(std::time::Instant::now).elapsed().as_secs_f64() * 1000.0
    }
}

/// The current timeline as JSON (`null` before the first map), with the
/// character's server position (`position`) for controllers that must not
/// read the render report while timing.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn json() -> String {
    let position = crate::FBS_WORLD.lock().unwrap().as_ref().map(|world| [world.char.x, world.char.y]);
    let mut value = serde_json::to_value(&*timeline()).unwrap_or_default();
    if let Some(object) = value.as_object_mut() {
        object.insert("position".into(), serde_json::json!(position));
    }
    value.to_string()
}

/// The minimap of `map` drew its image for the first time.
pub fn mark_minimap(map: &str) {
    if let Some(current) = timeline().as_mut() {
        if current.map == map && current.minimap_ms.is_none() {
            current.minimap_ms = Some(now_ms());
        }
    }
}

/// Load states of this frame's map and actor sprites.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Frame {
    pub map_data: bool,
    /// The map declares ground or scene objects.
    pub has_objects: bool,
    pub tiles: (u32, u32),
    pub objects: (u32, u32),
    pub actors: (u32, u32),
}

fn count(counts: &mut (u32, u32), loaded: bool) {
    counts.0 += u32::from(loaded);
    counts.1 += 1;
}

impl Timeline {
    /// Fold one frame's observation in at `now`; `map` is the character's.
    pub fn observe(&mut self, map: &str, frame: Frame, now: f64) {
        if self.map != map {
            *self = Timeline {
                map: map.to_owned(),
                enter_ms: Some(now),
                ..Default::default()
            };
        }
        let mark = |slot: &mut Option<f64>, reached: bool| {
            if reached && slot.is_none() {
                *slot = Some(now);
            }
        };
        mark(&mut self.map_data_ms, frame.map_data);
        let ready = |(loaded, total): (u32, u32)| frame.map_data && total > 0 && loaded == total;
        mark(&mut self.first_tile_ms, frame.map_data && frame.tiles.0 > 0);
        mark(&mut self.tiles_ms, ready(frame.tiles));
        let objects_drawn = if frame.has_objects { ready(frame.objects) } else { frame.map_data };
        mark(&mut self.objects_ms, objects_drawn);
        // Actors of the previous map can linger until the new map's data.
        mark(&mut self.first_actor_ms, frame.map_data && frame.actors.0 > 0);
        mark(&mut self.actors_ms, ready(frame.actors));
        if frame.actors.0 < frame.actors.1 {
            self.last_actor_loading_ms = Some(now);
        }
    }
}

/// `PostUpdate` system: observe this frame's map and actor sprites.
pub fn observe_map_change(
    sprites: Query<(&WorldVisualKey, &Sprite), With<WorldVisual>>,
    assets: Res<AssetServer>,
    grid: Res<crate::MapGrid>,
) {
    let map = crate::FBS_WORLD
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
        } else if key.starts_with("actor.") && key.ends_with(".sprite") && !key.starts_with("actor.player.local.") {
            &mut frame.actors
        } else {
            continue;
        };
        count(slot, matches!(assets.load_state(sprite.image.id()), LoadState::Loaded));
    }
    let mut timeline = timeline();
    let timeline = timeline.get_or_insert_with(Timeline::default);
    timeline.observe(&map, frame, now_ms());
    if let Some((frame_map, fetch_ms, decode_ms)) = MAP_FRAME.lock().unwrap_or_else(|p| p.into_inner()).as_ref() {
        if *frame_map == map && timeline.map_frame_fetch_ms.is_none() {
            timeline.map_frame_fetch_ms = Some(*fetch_ms);
            timeline.map_frame_decode_ms = Some(*decode_ms);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(map_data: bool, tiles: (u32, u32), objects: (u32, u32), actors: (u32, u32)) -> Frame {
        Frame { map_data, has_objects: true, tiles, objects, actors }
    }

    #[test]
    fn milestones_are_marked_once_at_the_first_frame_that_reaches_them() {
        // Arrange
        let mut timeline = Timeline::default();

        // Act
        timeline.observe("杭州城", frame(false, (0, 0), (0, 0), (0, 0)), 10.0);
        timeline.observe("杭州城", frame(true, (3, 9), (0, 4), (1, 2)), 20.0);
        timeline.observe("杭州城", frame(true, (9, 9), (4, 4), (1, 2)), 30.0);
        timeline.observe("杭州城", frame(true, (9, 9), (4, 4), (2, 2)), 40.0);
        timeline.observe("杭州城", frame(true, (8, 9), (4, 4), (2, 2)), 50.0);

        // Assert
        assert_eq!(timeline.enter_ms, Some(10.0));
        assert_eq!(timeline.map_data_ms, Some(20.0));
        assert_eq!((timeline.first_tile_ms, timeline.tiles_ms), (Some(20.0), Some(30.0)));
        assert_eq!(timeline.objects_ms, Some(30.0));
        assert_eq!((timeline.first_actor_ms, timeline.actors_ms), (Some(20.0), Some(40.0)));
        assert_eq!(timeline.last_actor_loading_ms, Some(30.0));
    }

    #[test]
    fn a_new_map_starts_a_new_timeline() {
        // Arrange
        let mut timeline = Timeline::default();
        timeline.observe("杭州城", frame(true, (1, 1), (0, 0), (0, 0)), 10.0);

        // Act
        timeline.observe("七星洞", frame(false, (0, 0), (0, 0), (0, 0)), 70.0);

        // Assert
        assert_eq!(timeline.map, "七星洞");
        assert_eq!(timeline.enter_ms, Some(70.0));
        assert_eq!((timeline.map_data_ms, timeline.tiles_ms), (None, None));
    }
}
