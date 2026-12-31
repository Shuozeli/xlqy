//! World object picking shared by the cursor/selection UI and the world
//! click handler: `KmObj::PtInObj` hit boxes (blade2/src/KmObj.cpp:395-439)
//! and the `KmGame::SelectObject` candidate order
//! (GameClient/Src/GameMain.cpp:2191-2277).

use std::collections::HashMap;

use bevy::prelude::{Resource, Vec2};

/// A source-plane point under the 画面缩放 world camera -> the point the
/// 100% view would have there, which every picker below is written against
/// (`400 + world - camera`).
pub(crate) fn unzoomed_plane_point(zoom: f32, source_x: f32, source_y: f32) -> (f32, f32) {
    let zoom = zoom.max(0.1);
    (400.0 + (source_x - 400.0) / zoom, 300.0 + (source_y - 300.0) / zoom)
}

/// `KmObj::PtInObj` (blade2/src/KmObj.cpp:416-438) without a sprite frame:
/// a 40 x 80 body box above the feet (`m_X - 20 .. m_X + 20`,
/// `m_Y - 80 .. m_Y`, strict bounds), plus the 12 px name strip above it
/// that is `strlen(m_DispName) * 6` wide (GBK bytes). With a frame the box
/// is the drawn frame (see [`ActorFrame`]).
const BODY_HALF_WIDTH: f32 = 20.0;
const BODY_HEIGHT: f32 = 80.0;
const NAME_HEIGHT: f32 = 12.0;
const NAME_BYTE_WIDTH: f32 = 6.0;

/// The frame an actor was drawn with, for `KmObj::PtInObj`
/// (`KmObj.cpp:413-419`): the current frame's minimal box (`TmImgFrame`
/// `OffsetX/OffsetY/Width/Height`, the visible pixels) placed at
/// `m_X - CenterX`, `m_Y - CenterY - m_Z`. Clicking anywhere inside it picks
/// the actor, not only the 40 x 80 fallback above the feet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ActorFrame {
    /// Where the actor's feet were drawn, in world pixels.
    pub feet: Vec2,
    /// The visible frame box as offsets from `feet`, source pixels, y down.
    pub min: Vec2,
    pub max: Vec2,
}

/// The frame every actor was drawn with last frame, by entity id. The
/// renderer refreshes it after cropping; pickers read it. An actor with no
/// drawn frame yet (still loading) uses the source's no-frame box.
#[derive(Resource, Default, Clone, Debug)]
pub struct ActorFrames {
    frames: HashMap<String, ActorFrame>,
}

impl ActorFrames {
    pub fn clear(&mut self) {
        self.frames.clear();
    }

    pub fn insert(&mut self, id: impl Into<String>, frame: ActorFrame) {
        self.frames.insert(id.into(), frame);
    }

    pub fn get(&self, id: &str) -> Option<&ActorFrame> {
        self.frames.get(id)
    }
}

/// An actor's `PtInObj` body box in world pixels (y down) and the top of its
/// name strip: the drawn frame when known, else `m_X - 20 .. m_X + 20`,
/// `m_Y - 80 .. m_Y`.
fn body_box(entity: &crate::ui::Entity, frames: &ActorFrames) -> (Vec2, Vec2, Vec2) {
    match frames.get(&entity.id) {
        Some(frame) => (frame.feet, frame.feet + frame.min, frame.feet + frame.max),
        None => {
            let feet = Vec2::new(entity.x as f32, entity.y as f32);
            (
                feet,
                feet + Vec2::new(-BODY_HALF_WIDTH, -BODY_HEIGHT),
                feet + Vec2::new(BODY_HALF_WIDTH, 0.0),
            )
        }
    }
}

/// Distance from the pointer to the box centre when the pointer is strictly
/// inside the world box `min..max` (source `nX > left && nX < right ...`).
fn box_distance(min: Vec2, max: Vec2, camera: Vec2, source_x: f32, source_y: f32) -> Option<f32> {
    let to_screen = |point: Vec2| Vec2::new(400.0, 300.0) + point - camera;
    let (min, max) = (to_screen(min), to_screen(max));
    let inside = source_x > min.x && source_x < max.x && source_y > min.y && source_y < max.y;
    inside.then(|| (Vec2::new(source_x, source_y) - (min + max) / 2.0).length())
}

/// Width in source pixels of a display name: GBK keeps ASCII at one byte and
/// every other character at two.
fn name_width(name: &str) -> f32 {
    name.chars()
        .map(|ch| if ch.is_ascii() { 1.0 } else { 2.0 })
        .sum::<f32>()
        * NAME_BYTE_WIDTH
}

/// Distance from the pointer to an actor's body centre when the pointer is
/// inside its `PtInObj` body box. The world is y-down, like the renderer and
/// the click picker: screen = centre + (world - camera).
#[cfg(test)]
pub(crate) fn hover_distance(
    entity_x: f32,
    entity_y: f32,
    camera: Vec2,
    source_x: f32,
    source_y: f32,
) -> Option<f32> {
    let feet = Vec2::new(entity_x, entity_y);
    box_distance(
        feet + Vec2::new(-BODY_HALF_WIDTH, -BODY_HEIGHT),
        feet + Vec2::new(BODY_HALF_WIDTH, 0.0),
        camera,
        source_x,
        source_y,
    )
}

/// The `PtInObj` name strip: `X = m_X - W / 2`, 12 px above the frame top
/// (`Y = m_Y - 12 - CenterY + OffsetY`; `m_Y - 12 - 80` without a frame).
fn in_name_strip(
    entity: &crate::ui::Entity,
    feet: Vec2,
    frame_top: f32,
    camera: Vec2,
    source_x: f32,
    source_y: f32,
) -> bool {
    let width = name_width(&entity.name);
    if width <= 0.0 {
        return false;
    }
    let left = 400.0 + feet.x - camera.x - width / 2.0;
    let top = 300.0 + frame_top - camera.y - NAME_HEIGHT;
    source_x > left && source_x < left + width && source_y > top && source_y < top + NAME_HEIGHT
}

/// `KmGame::SelectObject` list order: ground items (`m_MapItem`), then NPCs
/// (`m_NpcList`), then players with their pets and summons (`GetSelMpc`).
fn source_list_rank(entity: &crate::ui::Entity) -> u8 {
    match entity.kind.as_str() {
        "item" | "floor_item" => 0,
        "player" | "pet" | "summon" => 2,
        _ => 1,
    }
}

/// `KmObj::PtInObj` (`KmObj.cpp:403-407`): rejects unpeelable corpses, dead
/// task objects, and any stealthed actor with `m_Alpha > 0`.
pub fn is_selectable_by_viewer(
    world: &crate::ui::WorldSnapshot,
    entity: &crate::ui::Entity,
) -> bool {
    crate::corpse_peeling::is_selectable(entity)
        && !xlqy_core::entity_is_stealthed_from_viewer(
            world,
            entity,
            world.control.find_hide_seconds > 0,
        )
}

/// The selectable world entity under the source-space point `(x, y)` for a
/// specific viewer (applying `KmObj::PtInObj` stealth filtering).
pub fn hover_target_for_world<'w>(
    world: &'w crate::ui::WorldSnapshot,
    frames: &ActorFrames,
    camera: Vec2,
    source_x: f32,
    source_y: f32,
) -> Option<&'w crate::ui::Entity> {
    pick(world, frames, camera, (source_x, source_y), |_| true)
}

/// The actor under the source-space point `(x, y)` that a skill can aim at.
/// Loot, corpses and things to gather or open are looked through: a monster
/// standing on them is still the one the player points at.
pub fn hover_skill_target_for_world<'w>(
    world: &'w crate::ui::WorldSnapshot,
    frames: &ActorFrames,
    camera: Vec2,
    source_x: f32,
    source_y: f32,
) -> Option<&'w crate::ui::Entity> {
    pick(world, frames, camera, (source_x, source_y), |entity| {
        match entity.kind.as_str() {
            // A dead player can still be the target of a revival.
            "player" | "npc" | "pet" | "summon" => true,
            "enemy" => entity.state != 8 && (entity.hp_max <= 0 || entity.hp > 0),
            _ => false,
        }
    })
}

fn pick<'w>(
    world: &'w crate::ui::WorldSnapshot,
    frames: &ActorFrames,
    camera: Vec2,
    (source_x, source_y): (f32, f32),
    wanted: impl Fn(&crate::ui::Entity) -> bool,
) -> Option<&'w crate::ui::Entity> {
    world
        .entities
        .iter()
        .filter(|entity| wanted(entity) && is_selectable_by_viewer(world, entity))
        .filter_map(|entity| {
            let (feet, min, max) = body_box(entity, frames);
            box_distance(min, max, camera, source_x, source_y)
                .or_else(|| {
                    // The name strip is a hit after every body box.
                    in_name_strip(entity, feet, min.y, camera, source_x, source_y)
                        .then_some(f32::MAX)
                })
                .map(|distance| (source_list_rank(entity), distance, entity))
        })
        .min_by(|left, right| left.0.cmp(&right.0).then(left.1.total_cmp(&right.1)))
        .map(|(_, _, entity)| entity)
}

#[cfg(test)]
#[path = "object_selection_tests.rs"]
mod tests;
