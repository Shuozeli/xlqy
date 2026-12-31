//! Scene objects and portals.

use godot::{builtin::Rect2, classes::Texture2D};

use super::Frame;
use crate::map_view::{self, ViewGeometry};

pub(super) fn scene_object_rect(obj: &xlqy_core::MapSceneObject) -> Option<(f32, f32, f32, f32)> {
    let w = obj.x2 - obj.x1;
    let h = obj.y2 - obj.y1;
    if w <= 0 || h <= 0 {
        return None;
    }
    Some((obj.x1 as f32, obj.y1 as f32, obj.x2 as f32, obj.y2 as f32))
}

/// One scene object.
pub(super) fn draw_scene_object(frame: &mut Frame, idx: usize) {
    let grid = frame.grid;
    let ViewGeometry { scale, .. } = frame.view;
    let to_screen = frame.to_screen();
    let canvas = &mut *frame.canvas;
    let render_state = &mut *frame.render_state;
    let tex_cache = &mut *frame.tex_cache;
    let stats = &mut frame.stats;
    let obj = &grid.obj_scene[idx];
    if let Some((x1, y1, x2, y2)) = scene_object_rect(obj) {
        if !obj.sprite.is_empty() {
            if let Some(tex) =
                map_view::object_texture(render_state, tex_cache, stats, (false, idx), obj)
            {
                let tl = to_screen(x1, y1);
                canvas.draw_texture_rect(
                    &tex.upcast::<Texture2D>(),
                    Rect2::from_components(tl.x, tl.y, (x2 - x1) * scale, (y2 - y1) * scale),
                    false,
                );
            }
        }
    }
}

/// One portal.
pub(super) fn draw_portal(frame: &mut Frame, idx: usize) {
    let font = frame.font;
    let world = frame.world;
    let ViewGeometry { scale, .. } = frame.view;
    let to_screen = frame.to_screen();
    let canvas = &mut *frame.canvas;
    let render_state = &mut *frame.render_state;
    let font_px_12 = (12.0 * scale).round().clamp(12.0, 24.0) as i32;
    // Like the desktop client: only the destination label, centred
    // on the portal and painted in the shared draw order.
    let portal = &world.portals[idx];
    if let Some(f) = font {
        let sp = to_screen(portal.x as f32, portal.y as f32);
        map_view::draw_portal_label(canvas, f, render_state, sp, &portal.to, font_px_12);
    }
}
