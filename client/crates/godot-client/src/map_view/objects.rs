//! Map objects (buildings, trees, props) on the shared source clocks.

use glam::Vec2;
use godot::classes::ImageTexture;
use godot::obj::Gd;

use super::ViewGeometry;
use crate::object_clock::{object_sprite, Window};
use crate::tex_cache::GodotTextureCache;
use crate::world_scene::WorldRenderState;
use crate::MapGrid;

/// Map pieces counted by the last drawn frame, for the E2E render report.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MapDrawStats {
    /// Background tiles in view / drawn with their image / whose image failed.
    pub tiles_expected: u32,
    pub tiles_drawn: u32,
    pub tiles_failed: u32,
    /// Ground + scene objects in view / drawn / whose image failed.
    pub objects_visible: u32,
    pub objects_drawn: u32,
    pub objects_failed: u32,
}

/// Run this frame's 40 ms source ticks over the view (`KmObjList::Activate`):
/// each object keeps its own clock, frozen far off screen, and animates only
/// after it has been on the canvas once. A new map resets every clock.
pub fn advance_object_clocks(
    render_state: &mut WorldRenderState,
    grid: &MapGrid,
    view: &ViewGeometry,
    now_sec: f64,
) {
    let half = Vec2::new(view.half_w, view.half_h);
    let window = Window::new(
        (view.cam - half).floor().as_ivec2(),
        Vec2::new(grid.world_w, grid.world_h),
    )
    .with_canvas(half * 2.0);
    let seconds = render_state
        .object_clock_sec
        .map_or(0.0, |last| (now_sec - last).max(0.0) as f32);
    render_state.object_clock_sec = Some(now_sec);
    if render_state.object_clocks.advance(
        &grid.loaded_for,
        &grid.obj_ground,
        &grid.obj_scene,
        window,
        seconds,
    ) {
        render_state.object_displayed.clear();
    }
}

/// This tick's frame of one map object, or its last loaded frame while the
/// current one is still decoding (the desktop `MapObjectAnimation::image`).
pub fn object_texture(
    render_state: &mut WorldRenderState,
    tex_cache: &mut GodotTextureCache,
    stats: &mut MapDrawStats,
    slot: (bool, usize),
    obj: &xlqy_core::MapSceneObject,
) -> Option<Gd<ImageTexture>> {
    stats.objects_visible += 1;
    let frame = render_state.object_clocks.frame(slot.0, slot.1);
    let key = object_sprite(obj, frame);
    if let Some((tex, _, _)) = tex_cache.get_or_request(&key) {
        stats.objects_drawn += 1;
        render_state.object_displayed.insert(slot, key);
        return Some(tex);
    }
    if tex_cache.is_failed(&key) {
        stats.objects_failed += 1;
    }
    let last = render_state.object_displayed.get(&slot)?.clone();
    let (tex, _, _) = tex_cache.get_or_request(&last)?;
    stats.objects_drawn += 1;
    Some(tex)
}
