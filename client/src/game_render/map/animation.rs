//! Source map-object animation for the Bevy client.
//!
//! The per-object source clocks (`KmObjList::Activate` / `KmObj::NextFrame`)
//! live in `object_clock.rs`, shared with the native Godot client. This file
//! keeps the Bevy image handles: one strong handle per exported frame, and the
//! last loaded frame of each visual so a first-time frame never flashes blank.

use bevy::prelude::*;
use bevy::platform::collections::HashMap;

#[path = "object_clock.rs"]
mod object_clock;
#[cfg(test)]
use object_clock::{activate, next_frame, prime, ObjectClock};
pub(super) use object_clock::{frame_sprite, Window};
#[cfg(test)]
use xlqy_core::MapSceneObject;

/// Drop frame handles that no visible object used for this many ticks.
const FRAME_HANDLE_TTL_TICKS: u64 = 250;

#[derive(Resource, Default)]
pub struct MapObjectAnimation {
    clocks: object_clock::ObjectClocks,
    frames: HashMap<String, (Handle<Image>, u64)>,
    displayed: HashMap<String, Handle<Image>>,
}

impl MapObjectAnimation {
    /// Current frame of `objects[index]` in the ground or scene layer.
    pub(super) fn frame(&self, ground: bool, index: usize) -> u16 {
        self.clocks.frame(ground, index)
    }

    /// Strong per-frame handle; keep showing the last loaded frame of this
    /// visual while a first-time frame is still decoding.
    pub(super) fn image(&mut self, assets: &AssetServer, key: &str, url: String) -> Handle<Image> {
        let url = crate::runtime_config::art_set::address(url);
        let ticks = self.clocks.ticks();
        let entry = self
            .frames
            .entry(url)
            .or_insert_with_key(|url| (crate::load_runtime_image(assets, url.clone()), ticks));
        entry.1 = ticks;
        let requested = entry.0.clone();
        if matches!(
            assets.load_state(requested.id()),
            bevy::asset::LoadState::Loaded
        ) {
            self.displayed.insert(key.to_owned(), requested.clone());
            return requested;
        }
        self.displayed.get(key).cloned().unwrap_or(requested)
    }

    pub(super) fn advance(&mut self, grid: &crate::MapGrid, window: Window, seconds: f32) {
        let reset = self.clocks.advance(
            &grid.loaded_for,
            &grid.obj_ground,
            &grid.obj_scene,
            window,
            seconds,
        );
        if reset {
            // `KmGame::LoadMap`: a new object list owns no frames yet.
            self.frames.clear();
            self.displayed.clear();
        }
        let ticks = self.clocks.ticks();
        self.frames
            .retain(|_, (_, used)| ticks.saturating_sub(*used) <= FRAME_HANDLE_TTL_TICKS);
    }
}

pub(in crate::game_render) fn advance_object_animation(
    timeline: Res<crate::clock::RenderTimeline>,
    walker: Res<crate::Walker>,
    grid: Res<crate::MapGrid>,
    mut animation: ResMut<MapObjectAnimation>,
) {
    let half = walker.view.half_extents();
    let origin = (walker.display_camera() - half).floor().as_ivec2();
    let window = Window::new(origin, Vec2::new(grid.world_w, grid.world_h)).with_canvas(half * 2.0);
    animation.advance(&grid, window, timeline.delta_seconds());
}

#[cfg(test)]
#[path = "animation_tests.rs"]
mod tests;
