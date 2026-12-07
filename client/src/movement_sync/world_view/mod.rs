//! 画面缩放: the world camera transform between the letterboxed 800x600
//! source plane (or widescreen 1:1 isotropic viewport in mobile HUD mode) and
//! world coordinates.
//!
//! The windows, pre-game screens and cursor stay on the 800x600 source plane
//! at its uniform letterbox scale. Only the world zooms (and, in mobile HUD
//! mode, expands its visible half-extents across the full viewport at the same
//! uniform 1:1 `plane_scale`, never stretching X vs Y): at zoom `z` one world
//! pixel is drawn as `z` source pixels. Every world renderer, culling
//! rectangle, click and hover mapping goes through this one type so drawing
//! and picking agree.

use bevy::prelude::Vec2;

/// Half of the source 800x600 view, in source-plane pixels.
pub(crate) const SOURCE_HALF: Vec2 = Vec2::new(400.0, 300.0);

/// Half-extents of a `width x height` window in isotropic source-plane pixels
/// (`scale_x == scale_y == logical_scale(width, height)`). A 4:3 window gives
/// `(400, 300)`; a 20:9 landscape phone gives `(666.7, 300)` without stretching.
pub(crate) fn viewport_plane_half(width: f32, height: f32) -> Vec2 {
    if width <= 0.0 || height <= 0.0 {
        return SOURCE_HALF;
    }
    let scale = crate::game_ui::root::logical_scale(width, height);
    Vec2::new((width * 0.5) / scale, (height * 0.5) / scale).max(SOURCE_HALF)
}

/// The world view of one frame: the effective zoom and visible source-plane
/// half-extents for the current map.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct WorldView {
    zoom: f32,
    plane_half: Vec2,
}

impl Default for WorldView {
    /// The source view (100%); `camera_system` applies the player's setting.
    fn default() -> Self {
        Self {
            zoom: 1.0,
            plane_half: SOURCE_HALF,
        }
    }
}

impl WorldView {
    /// The effective view for a `world_w x world_h` map on the 800x600 plane.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn for_map(requested: f32, world_w: f32, world_h: f32) -> Self {
        Self::for_viewport(requested, world_w, world_h, SOURCE_HALF)
    }

    /// The effective view for a `world_w x world_h` map covering `plane_half`
    /// isotropic source-plane pixels around the camera. A map narrower or
    /// shorter than the view zooms in only as far as it must to fill the
    /// plane, so the camera clamp never shows past the map edge.
    pub(crate) fn for_viewport(
        requested: f32,
        world_w: f32,
        world_h: f32,
        plane_half: Vec2,
    ) -> Self {
        let plane_half = plane_half.max(SOURCE_HALF);
        let requested = requested.clamp(0.1, 1.0);
        if world_w <= 0.0 || world_h <= 0.0 {
            return Self {
                zoom: requested,
                plane_half,
            };
        }
        let fill = (2.0 * plane_half.x / world_w).max(2.0 * plane_half.y / world_h);
        Self {
            zoom: requested.max(fill).min(1.0),
            plane_half,
        }
    }

    pub(crate) fn zoom(self) -> f32 {
        self.zoom
    }

    /// Half of the visible plane before `zoom`, in source-plane pixels.
    pub(crate) fn plane_half(self) -> Vec2 {
        self.plane_half
    }

    /// Half of the visible world area, in world pixels.
    pub(crate) fn half_extents(self) -> Vec2 {
        self.plane_half / self.zoom
    }

    /// Visible world rectangle `(left, top, right, bottom)` around `camera`.
    pub(crate) fn rect(self, camera: Vec2) -> (f32, f32, f32, f32) {
        let half = self.half_extents();
        (
            camera.x - half.x,
            camera.y - half.y,
            camera.x + half.x,
            camera.y + half.y,
        )
    }

    /// Screen pixels per world pixel for a plane drawn at `plane_scale`
    /// (always uniform `scale_x == scale_y`, never non-uniformly stretched).
    pub(crate) fn world_scale(self, plane_scale: f32) -> f32 {
        plane_scale * self.zoom
    }

    /// Offset from the window centre (screen pixels) -> offset from the
    /// camera (world pixels), or `None` outside the active plane.
    pub(crate) fn screen_offset_to_world(self, plane_scale: f32, offset: Vec2) -> Option<Vec2> {
        let plane = offset / plane_scale;
        (plane.x.abs() <= self.plane_half.x && plane.y.abs() <= self.plane_half.y)
            .then(|| plane / self.zoom)
    }

    /// The same offset clamped to the active plane like the source `m_MouseX/Y`.
    pub(crate) fn clamped_screen_offset_to_world(
        self,
        plane_scale: f32,
        offset: Vec2,
        max: Vec2,
    ) -> Vec2 {
        (offset / plane_scale).clamp(-self.plane_half, max) / self.zoom
    }

    /// A source-plane point (as the cursor sees it) -> the point the 100%
    /// view would have there: `KmObj::PtInObj`-style pickers written against
    /// `400 + world - camera` stay exact at every zoom and aspect ratio.
    pub(crate) fn plane_to_unzoomed(self, plane: Vec2) -> Vec2 {
        SOURCE_HALF + (plane - SOURCE_HALF) / self.zoom
    }

    /// World point -> source-plane point (inverse of picking).
    #[cfg(test)]
    pub(crate) fn world_to_plane(self, world: Vec2, camera: Vec2) -> Vec2 {
        SOURCE_HALF + (world - camera) * self.zoom
    }

    /// Source `KmMap::MoveTo`: the view's top-left follows `pos` but stays in
    /// `[0, map - view]` (clamped to 0 when the map is smaller than the view).
    pub(crate) fn camera_center(self, pos: Vec2, world_w: f32, world_h: f32) -> Vec2 {
        if world_w <= 0.0 || world_h <= 0.0 {
            return pos;
        }
        let half = self.half_extents();
        let left = (pos.x - half.x).min(world_w - 2.0 * half.x).max(0.0);
        let top = (pos.y - half.y).min(world_h - 2.0 * half.y).max(0.0);
        Vec2::new(left + half.x, top + half.y)
    }
}

#[cfg(test)]
mod tests;
