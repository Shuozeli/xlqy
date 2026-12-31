//! The ground and the things that lie on it.

use godot::{
    builtin::{Color, Rect2},
    classes::Texture2D,
};

use super::{scene_object::scene_object_rect, Frame, MARGIN};
use crate::{
    map_view::{self, ViewGeometry},
    world_overlays::all_hurt_digit_paths,
};

const LOADING_GRID_CELL: f32 = 256.0;

/// The tiles of the ground.
pub(super) fn draw_ground(frame: &mut Frame) {
    let world = frame.world;
    let grid = frame.grid;
    let vp_w = frame.vp_w;
    let vp_h = frame.vp_h;
    let view = frame.view;
    let ViewGeometry {
        scale,
        half_w,
        half_h,
        cam,
        ..
    } = view;
    let to_screen = frame.to_screen();
    let canvas = &mut *frame.canvas;
    let render_state = &mut *frame.render_state;
    let tex_cache = &mut *frame.tex_cache;
    let stats = &mut frame.stats;
    let base_map = world.char.map.split('@').next().unwrap_or(&world.char.map);
    let mut tiles_all_ready = false;
    if grid.loaded_for == base_map
        && grid.tile_cols > 0
        && grid.tile_rows > 0
        && !grid.tile_base.is_empty()
    {
        tiles_all_ready = map_view::draw_ground(
            canvas,
            &mut render_state.ground,
            tex_cache,
            grid,
            &view,
            (vp_w, vp_h),
            stats,
        );
    } else if grid.loaded_for == base_map && !grid.img.is_empty() && grid.world_w > 0.0 {
        stats.tiles_expected += 1;
        if tex_cache.is_failed(&grid.img) {
            stats.tiles_failed += 1;
        }
        if let Some((tex, _, _)) = tex_cache.get_or_request(&grid.img) {
            stats.tiles_drawn += 1;
            tiles_all_ready = true;
            let tl = to_screen(0.0, 0.0);
            let rect =
                Rect2::from_components(tl.x, tl.y, grid.world_w * scale, grid.world_h * scale);
            canvas.draw_texture_rect(&tex.upcast::<Texture2D>(), rect, false);
        }
    }

    if !tiles_all_ready && (grid.loaded_for != base_map || grid.tile_cols == 0) {
        let c0 = ((cam.x - half_w) / LOADING_GRID_CELL).floor() as i32;
        let c1 = ((cam.x + half_w) / LOADING_GRID_CELL).ceil() as i32;
        let r0 = ((cam.y - half_h) / LOADING_GRID_CELL).floor() as i32;
        let r1 = ((cam.y + half_h) / LOADING_GRID_CELL).ceil() as i32;
        for r in r0..=r1 {
            for c in c0..=c1 {
                let tl = to_screen(c as f32 * LOADING_GRID_CELL, r as f32 * LOADING_GRID_CELL);
                let col = if (r + c).rem_euclid(2) == 0 {
                    Color::from_rgb(0.10, 0.12, 0.10)
                } else {
                    Color::from_rgb(0.08, 0.10, 0.08)
                };
                canvas.draw_rect(
                    Rect2::from_components(
                        tl.x,
                        tl.y,
                        (LOADING_GRID_CELL - 1.0) * scale,
                        (LOADING_GRID_CELL - 1.0) * scale,
                    ),
                    col,
                );
            }
        }
    }
    render_state.map_tiles_loaded = tiles_all_ready;
    if tiles_all_ready && !render_state.hurt_digits_warmed {
        render_state.hurt_digits_warmed = true;
        for path in all_hurt_digit_paths() {
            tex_cache.prefetch(&path);
        }
        tex_cache.prefetch("assets/ui/items/vending-sign_f000.png");
    }
}

/// Scene objects on the ground layer (`obj_ground`), and the target ring.
pub(super) fn draw_ground_objects(frame: &mut Frame) {
    let world = frame.world;
    let model = frame.model;
    let grid = frame.grid;
    let remote_positions = frame.remote_positions;
    let remote_lifts = frame.remote_lifts;
    let now_sec = frame.now_sec;
    let now_ms = frame.now_ms;
    let view = frame.view;
    let ViewGeometry {
        scale,
        half_w,
        half_h,
        cam,
        ..
    } = view;
    let to_screen = frame.to_screen();
    let canvas = &mut *frame.canvas;
    let render_state = &mut *frame.render_state;
    let tex_cache = &mut *frame.tex_cache;
    let stats = &mut frame.stats;
    let view_min_x = cam.x - half_w - MARGIN;
    let view_max_x = cam.x + half_w + MARGIN;
    let view_min_y = cam.y - half_h - MARGIN;
    let view_max_y = cam.y + half_h + MARGIN;
    map_view::advance_object_clocks(render_state, grid, &view, now_sec);
    for (idx, obj) in grid.obj_ground.iter().enumerate() {
        let Some((x1, y1, x2, y2)) = scene_object_rect(obj) else {
            continue;
        };
        if x2 < view_min_x || x1 > view_max_x || y2 < view_min_y || y1 > view_max_y {
            continue;
        }
        if obj.sprite.is_empty() {
            continue;
        }
        if let Some(tex) =
            map_view::object_texture(render_state, tex_cache, stats, (true, idx), obj)
        {
            let tl = to_screen(x1, y1);
            let rect = Rect2::from_components(tl.x, tl.y, (x2 - x1) * scale, (y2 - y1) * scale);
            canvas.draw_texture_rect(&tex.upcast::<Texture2D>(), rect, false);
        }
    }

    map_view::draw_target_ring(
        canvas,
        tex_cache,
        (world, remote_positions, remote_lifts),
        model.locked_target_id.as_deref(),
        &to_screen,
        scale,
        now_ms,
    );
}
