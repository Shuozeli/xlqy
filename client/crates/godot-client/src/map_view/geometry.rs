//! The world view of one frame.

use glam::Vec2;

use crate::world_scene::{LOGICAL_HEIGHT, LOGICAL_WIDTH};
use crate::{ui, Walker};

/// Pinch/settings zoom range on the phone. Deliberately wider than the
/// desktop's 0.5–1.0 (see `GameCore` camera follow).
pub(super) const MIN_ZOOM: f32 = 0.5;
pub(super) const MAX_ZOOM: f32 = 2.0;

/// One frame's world view. Drawing, tap picking and the E2E render report all
/// use this one value, so what is reported is what is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewGeometry {
    /// Effective world zoom after the fill rule.
    pub zoom: f32,
    /// Screen pixels per world pixel.
    pub scale: f32,
    /// Half of the visible world area, in world pixels.
    pub half_w: f32,
    pub half_h: f32,
    /// Camera centre in world pixels.
    pub cam: Vec2,
}

/// The view of a `world_w x world_h` map on a `vp_w x vp_h` screen.
///
/// Like the desktop `WorldView::for_map`, a map narrower or shorter than the
/// zoomed view zooms in only as far as it must to fill the screen, and the
/// camera follows the source `KmMap::MoveTo`: the view's top-left stays in
/// `[0, map - view]` (0 when the map is smaller even at the closest zoom), so
/// the view never shows past the edge of a map that can fill the screen.
pub fn view_geometry(
    vp_w: f32,
    vp_h: f32,
    requested_zoom: f32,
    follow: Vec2,
    world_w: f32,
    world_h: f32,
) -> ViewGeometry {
    let base_scale = (vp_w / LOGICAL_WIDTH).max(vp_h / LOGICAL_HEIGHT).max(0.5);
    let mut zoom = requested_zoom.clamp(MIN_ZOOM, MAX_ZOOM);
    let has_map = world_w > 0.0 && world_h > 0.0;
    if has_map {
        let fill = (vp_w / (base_scale * world_w)).max(vp_h / (base_scale * world_h));
        zoom = zoom.max(fill).min(MAX_ZOOM);
    }
    let scale = base_scale * zoom;
    let half_w = (vp_w * 0.5) / scale;
    let half_h = (vp_h * 0.5) / scale;
    let cam = if has_map {
        let left = (follow.x - half_w).min(world_w - 2.0 * half_w).max(0.0);
        let top = (follow.y - half_h).min(world_h - 2.0 * half_h).max(0.0);
        Vec2::new(left + half_w, top + half_h)
    } else {
        follow
    };
    ViewGeometry {
        zoom,
        scale,
        half_w,
        half_h,
        cam,
    }
}

/// The point the camera follows: the smoothed camera once it is primed, else
/// the walker camera, else the hero.
pub fn camera_follow(walker: &Walker, world: &ui::WorldSnapshot) -> Vec2 {
    if walker.smooth_camera_ready {
        walker.smooth_camera
    } else if walker.camera != Vec2::ZERO {
        walker.camera
    } else if walker.have_pos {
        walker.pos
    } else {
        Vec2::new(world.char.x as f32, world.char.y as f32)
    }
}
