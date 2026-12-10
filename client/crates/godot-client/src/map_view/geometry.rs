//! The world view of one frame.

use glam::Vec2;

use crate::world_scene::{LOGICAL_HEIGHT, LOGICAL_WIDTH};
use crate::{ui, Walker};

/// Pinch/settings zoom range on the phone. Deliberately wider than the
/// desktop's 0.5–1.0 (see `GameCore` camera follow).
pub(super) const MIN_ZOOM: f32 = 0.5;
pub(super) const MAX_ZOOM: f32 = 2.0;

/// 人物缩小、视野拉远: the phone draws the whole world layer (map, objects,
/// actors, effects, overhead names and bars) at this fraction of the
/// crop-to-fill scale, before the 画面缩放 setting or a pinch applies. At the
/// default 70% zoom a 20:9 phone shows about 1520x690 world pixels instead of
/// 1140x510, so characters are drawn a quarter smaller. The HUD is Godot
/// `Control`s on their own canvas and keeps its size and touch targets. Drawing,
/// tap picking and the E2E report all read the scale from [`view_geometry`].
pub const PHONE_WORLD_SCALE: f32 = 0.75;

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
    let base_scale = (vp_w / LOGICAL_WIDTH).max(vp_h / LOGICAL_HEIGHT).max(0.5) * PHONE_WORLD_SCALE;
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

impl ViewGeometry {
    /// Where world point `world` lands on a `vp_w x vp_h` screen.
    pub fn world_to_screen(&self, vp_w: f32, vp_h: f32, world: Vec2) -> Vec2 {
        Vec2::new(
            vp_w * 0.5 + (world.x - self.cam.x) * self.scale,
            vp_h * 0.5 + (world.y - self.cam.y) * self.scale,
        )
    }

    /// The world point under screen point `screen`: the exact inverse of
    /// [`Self::world_to_screen`], used by tap picking.
    pub fn screen_to_world(&self, vp_w: f32, vp_h: f32, screen: Vec2) -> Vec2 {
        Vec2::new(
            self.cam.x + (screen.x - vp_w * 0.5) / self.scale,
            self.cam.y + (screen.y - vp_h * 0.5) / self.scale,
        )
    }
}

/// The point the camera follows: the smoothed camera once it is primed, else
/// the walker camera, else the drawn hero.
pub fn camera_follow(walker: &Walker, world: &ui::WorldSnapshot) -> Vec2 {
    if walker.smooth_camera_ready {
        walker.smooth_camera
    } else if walker.camera != Vec2::ZERO {
        walker.camera
    } else {
        hero_draw_pos(walker, world)
    }
}

/// Where the hero is drawn this frame: between its last two 40 ms movement
/// ticks (`Walker::display_pos`, as on desktop), so walking moves every
/// display frame instead of jumping 25 times a second. Game logic (routes,
/// targeting, taps) keeps the tick position `walker.pos`.
pub fn hero_draw_pos(walker: &Walker, world: &ui::WorldSnapshot) -> Vec2 {
    if walker.have_pos {
        walker.display_pos()
    } else {
        Vec2::new(world.char.x as f32, world.char.y as f32)
    }
}

/// One frame of the camera follow. The camera chases the drawn hero (`drawn`)
/// with a 65 ms ease when 平滑滚屏 is on, sits on it when off, and snaps when
/// more than 400 px behind (a portal or teleport). `walker.camera` keeps the
/// tick position `hero`.
pub fn follow_camera(walker: &mut Walker, hero: Vec2, drawn: Vec2, smooth_scroll: bool, dt: f32) {
    walker.camera = hero;
    if !walker.smooth_camera_ready || (walker.smooth_camera - drawn).length() > 400.0 {
        walker.smooth_camera = drawn;
        walker.smooth_camera_ready = true;
    } else if smooth_scroll {
        let alpha = 1.0 - (-dt.min(0.1) / 0.065).exp();
        walker.smooth_camera = walker.smooth_camera.lerp(drawn, alpha);
    } else {
        walker.smooth_camera = drawn;
    }
}
