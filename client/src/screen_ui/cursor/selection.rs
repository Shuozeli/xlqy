//! The object under the mouse, `KmGame::m_SelObj`.
//!
//! `KmGame::SelectObject` (GameClient/Src/GameMain.cpp:2191-2277) runs every
//! game tick. It returns before touching `m_SelObj` while the mouse is over a
//! visible UI window, so the previous object stays selected (and lit). Off the
//! windows it clears the old object's `m_Blend` and re-selects in source order:
//! ground items, NPCs (monsters, talk NPCs, dig/gather/chest objects and
//! peelable corpses), then other players with their pets and summons. Each
//! candidate is accepted by `KmObj::PtInObj` (blade2/src/KmObj.cpp:395-439),
//! which rejects an unpeelable corpse. The cursor shape and the selection
//! highlight both read this one candidate so they always agree.

use bevy::prelude::Vec2;
use bevy_egui::egui;

#[cfg(test)]
pub(crate) use crate::object_selection::hover_distance;
pub use crate::object_selection::{hover_target_for_world, is_selectable_by_viewer};

/// Where the mouse is this tick, in the 800 x 600 source plane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MouseSpot {
    /// No pointer, or the pointer is outside the game plane.
    Away,
    /// Over a visible UI window: `SelectObject` returns early.
    OverWindow,
    /// Over the world at this source-space point.
    World(f32, f32),
}

impl MouseSpot {
    /// The same spot with a world point unzoomed from the 画面缩放 view, so
    /// the source pickers hit the actor drawn under the pointer.
    pub fn unzoomed(self, zoom: f32) -> Self {
        match self {
            Self::World(x, y) => {
                let (x, y) = crate::object_selection::unzoomed_plane_point(zoom, x, y);
                Self::World(x, y)
            }
            other => other,
        }
    }
}

/// One `KmGame::SelectObject` tick: the next `m_SelObj` entity id.
pub fn next_selection(
    previous: Option<String>,
    world: &crate::ui::WorldSnapshot,
    frames: &crate::object_selection::ActorFrames,
    camera: Vec2,
    spot: MouseSpot,
) -> Option<String> {
    match spot {
        MouseSpot::Away => None,
        // `KmGame::DeleteSpcObj` drops a removed object; a kept selection
        // must also still pass `PtInObj` (a corpse that lost its peel).
        MouseSpot::OverWindow => previous.filter(|id| {
            world
                .entities
                .iter()
                .any(|entity| entity.id == *id && is_selectable_by_viewer(world, entity))
        }),
        MouseSpot::World(x, y) => {
            hover_target_for_world(world, frames, camera, x, y).map(|entity| entity.id.clone())
        }
    }
}

/// Classify the egui pointer against the source plane and the windows.
pub fn mouse_spot(
    context: &egui::Context,
    plane: crate::screen_ui::root::SourcePlane,
    interactive: &[egui::Rect],
) -> MouseSpot {
    // The world is picked on the unplaced plane at every 界面缩放 step.
    let plane = plane.base();
    let Some(pointer) = context.pointer_latest_pos() else {
        return MouseSpot::Away;
    };
    if !plane.rect.contains(pointer) {
        return MouseSpot::Away;
    }
    if interactive.iter().any(|rect| rect.contains(pointer)) {
        return MouseSpot::OverWindow;
    }
    MouseSpot::World(
        (pointer.x - plane.origin.x) / plane.scale,
        (pointer.y - plane.origin.y) / plane.scale,
    )
}

#[cfg(test)]
#[path = "selection_tests.rs"]
mod tests;
