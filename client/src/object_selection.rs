//! World object picking shared by the cursor/selection UI and the world
//! click handler: `KmObj::PtInObj` hit boxes (blade2/src/KmObj.cpp:395-439)
//! and the `KmGame::SelectObject` candidate order
//! (GameClient/Src/GameMain.cpp:2191-2277).

use bevy::prelude::Vec2;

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
/// that is `strlen(m_DispName) * 6` wide (GBK bytes).
const BODY_HALF_WIDTH: f32 = 20.0;
const BODY_HEIGHT: f32 = 80.0;
const NAME_HEIGHT: f32 = 12.0;
const NAME_BYTE_WIDTH: f32 = 6.0;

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
pub(crate) fn hover_distance(
    entity_x: f32,
    entity_y: f32,
    camera: Vec2,
    source_x: f32,
    source_y: f32,
) -> Option<f32> {
    let feet_x = 400.0 + entity_x - camera.x;
    let feet_y = 300.0 + entity_y - camera.y;
    let dx = source_x - feet_x;
    let dy = source_y - feet_y;
    let inside = dx.abs() < BODY_HALF_WIDTH && dy > -BODY_HEIGHT && dy < 0.0;
    inside.then(|| Vec2::new(dx, dy + BODY_HEIGHT / 2.0).length())
}

/// The `PtInObj` name strip: `X = m_X - W / 2`, `Y = m_Y - 12 - 80`.
fn in_name_strip(entity: &crate::ui::Entity, camera: Vec2, source_x: f32, source_y: f32) -> bool {
    let width = name_width(&entity.name);
    if width <= 0.0 {
        return false;
    }
    let left = 400.0 + entity.x as f32 - camera.x - width / 2.0;
    let top = 300.0 + entity.y as f32 - camera.y - NAME_HEIGHT - BODY_HEIGHT;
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
pub fn hover_target_for_world(
    world: &crate::ui::WorldSnapshot,
    camera: Vec2,
    source_x: f32,
    source_y: f32,
) -> Option<&crate::ui::Entity> {
    world
        .entities
        .iter()
        .filter(|entity| is_selectable_by_viewer(world, entity))
        .filter_map(|entity| {
            hover_distance(entity.x as f32, entity.y as f32, camera, source_x, source_y)
                .or_else(|| {
                    // The name strip is a hit after every body box.
                    in_name_strip(entity, camera, source_x, source_y).then_some(f32::MAX)
                })
                .map(|distance| (source_list_rank(entity), distance, entity))
        })
        .min_by(|left, right| left.0.cmp(&right.0).then(left.1.total_cmp(&right.1)))
        .map(|(_, _, entity)| entity)
}
