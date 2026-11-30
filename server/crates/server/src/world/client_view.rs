//! 画面缩放 edge visibility: the one place that decides which part of a map a
//! client can see, so every near-list introduction, refresh and nearby
//! broadcast filter agrees with the client camera.
//!
//! Source: the Windows server introduces actors inside `SMALL_WIDTH x
//! SMALL_HEIGHT` (1024 x 768, strict) of the *player* (`SendMapNpc`,
//! `SendMapItem`) and refreshes after `SMALL_* / 2` of movement
//! (`RecvSpcRun`). Its client always shows 800 x 600 and `KmMap::MoveTo`
//! clamps that view's top-left into `[0, map - 800x600]`, so even at a map
//! corner the far side of the view is only 800 px from the player and the
//! player-centred box leaves a 224 x 168 margin. (`KmGame::MoveMap` is only
//! the smooth-scroll follow of that camera; it trails the player and never
//! leads it past the clamp.)
//!
//! Here the world zooms out to 50% (`800/0.5 x 600/0.5` world pixels), and the
//! client clamps that wider view the same way (`WorldView::camera_center`).
//! At an edge the camera centre then sits up to 800 x 600 px inside the map
//! from the player and the far side of the view reaches two half-widths away:
//! a player-centred box left a strip without actors (576 px at 50%, 310 px at
//! 60%, 118 px at 70%). This box is therefore centred on the client's
//! *effective* camera for the widest view instead: same 1024 x 768 half
//! extents, same strict comparison, shifted toward the map interior only when
//! the camera is clamped. In the interior it is the source box exactly.
//!
//! The widest view contains every narrower one (a clamped 1-D view `[c-h,
//! c+h]` with larger `h` contains the one with smaller `h`), so covering the
//! 50% camera covers 60/70/.../100% too. Inside the map the shifted box also
//! contains the source player-centred box, so the client never loses an actor
//! the source would have shown it.
//!
//! The assistant keeps the source semantics: it scans the client's
//! `m_NpcList`, which the source filled with the player-centred box. That
//! subset is tracked separately (`ClientView::source_introduces`).

use super::{
    SOURCE_NPC_VIEW_HEIGHT, SOURCE_NPC_VIEW_WIDTH, SOURCE_PLAYER_BROADCAST_HEIGHT,
    SOURCE_PLAYER_BROADCAST_WIDTH, WIDEST_CLIENT_VIEW_PERCENT,
};

/// Map size in world pixels, as the client camera clamps against it
/// (`MapResource.world_width/height` = obstacle `cols * 64 x rows * 32`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapPixelSize {
    pub width: u32,
    pub height: u32,
}

/// One client's view of its map at one player position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientView {
    pub player_x: u16,
    pub player_y: u16,
    /// Centre of the widest (50%) client camera after the map-edge clamp.
    pub centre_x: u16,
    pub centre_y: u16,
    map_size: Option<MapPixelSize>,
}

impl ClientView {
    /// The view of a player at `(x, y)` on a map of `map_size`. An unknown
    /// size (no obstacle grid) keeps the source player-centred box.
    pub fn at(map_size: Option<MapPixelSize>, x: u16, y: u16) -> Self {
        let (centre_x, centre_y) = match map_size {
            Some(size) => {
                let (half_x, half_y) = view_half_extents(size, WIDEST_CLIENT_VIEW_PERCENT);
                (
                    clamped_centre(x, half_x, size.width),
                    clamped_centre(y, half_y, size.height),
                )
            }
            None => (x, y),
        };
        Self {
            player_x: x,
            player_y: y,
            centre_x,
            centre_y,
            map_size,
        }
    }

    /// The source player-centred view (tests and fixtures without a map).
    #[cfg(test)]
    pub fn player_centred(x: u16, y: u16) -> Self {
        Self::at(None, x, y)
    }

    pub fn map_size(&self) -> Option<MapPixelSize> {
        self.map_size
    }

    /// `SendMapNpc` / `SendMapItem` introduction rectangle, centred on the
    /// clamped widest camera. Everything the client can draw is inside it.
    pub fn introduces(&self, x: u16, y: u16) -> bool {
        x.abs_diff(self.centre_x) < SOURCE_NPC_VIEW_WIDTH
            && y.abs_diff(self.centre_y) < SOURCE_NPC_VIEW_HEIGHT
    }

    /// The source rectangle around the player itself: what the original
    /// client's `m_NpcList` held, and so what the assistant may scan.
    pub fn source_introduces(&self, x: u16, y: u16) -> bool {
        x.abs_diff(self.player_x) < SOURCE_NPC_VIEW_WIDTH
            && y.abs_diff(self.player_y) < SOURCE_NPC_VIEW_HEIGHT
    }

    /// `IsFarAway` (strict `>`): a retained far actor survives a refresh
    /// while it is within this inclusive rectangle.
    pub fn retains(&self, x: u16, y: u16) -> bool {
        x.abs_diff(self.centre_x) <= SOURCE_NPC_VIEW_WIDTH
            && y.abs_diff(self.centre_y) <= SOURCE_NPC_VIEW_HEIGHT
    }

    /// `BroadCastMap` (`NEAR_WIDTH x NEAR_HEIGHT`) reach for actor motion and
    /// actor effects drawn in this view.
    pub fn broadcast_reaches(&self, x: u16, y: u16) -> bool {
        x.abs_diff(self.centre_x) < SOURCE_PLAYER_BROADCAST_WIDTH
            && y.abs_diff(self.centre_y) < SOURCE_PLAYER_BROADCAST_HEIGHT
    }

    /// Distance the camera centre moved since `origin` (refresh decisions).
    pub fn centre_moved_from(&self, origin: &ClientView) -> (u16, u16) {
        (
            self.centre_x.abs_diff(origin.centre_x),
            self.centre_y.abs_diff(origin.centre_y),
        )
    }

    /// The client's visible world rectangle `(left, top, right, bottom)` at
    /// `percent` zoom, mirroring `WorldView::for_map` + `camera_center`.
    #[cfg(test)]
    pub fn camera_rect(&self, percent: u16) -> (f64, f64, f64, f64) {
        let Some(size) = self.map_size else {
            let (half_x, half_y) = (40_000.0 / f64::from(percent), 30_000.0 / f64::from(percent));
            let (x, y) = (f64::from(self.player_x), f64::from(self.player_y));
            return (x - half_x, y - half_y, x + half_x, y + half_y);
        };
        let (half_x, half_y) = view_half_extents(size, percent);
        let left = clamped_left(self.player_x, half_x, size.width);
        let top = clamped_left(self.player_y, half_y, size.height);
        (left, top, left + 2.0 * half_x, top + 2.0 * half_y)
    }
}

/// `WorldView::for_map`: a map narrower or shorter than the zoomed view zooms
/// in only as far as it must to fill the 800 x 600 plane (never past 100%).
fn view_half_extents(size: MapPixelSize, percent: u16) -> (f64, f64) {
    let requested = (f64::from(percent) / 100.0).clamp(0.1, 1.0);
    let (width, height) = (f64::from(size.width), f64::from(size.height));
    let zoom = if width <= 0.0 || height <= 0.0 {
        requested
    } else {
        requested.max((800.0 / width).max(600.0 / height)).min(1.0)
    };
    (400.0 / zoom, 300.0 / zoom)
}

/// `WorldView::camera_center` along one axis: the view's left edge follows
/// the player but stays in `[0, map - view]` (0 when the map is smaller).
fn clamped_left(pos: u16, half: f64, extent: u32) -> f64 {
    (f64::from(pos) - half)
        .min(f64::from(extent) - 2.0 * half)
        .max(0.0)
}

fn clamped_centre(pos: u16, half: f64, extent: u32) -> u16 {
    let centre = clamped_left(pos, half, extent) + half;
    centre.round().clamp(0.0, f64::from(u16::MAX)) as u16
}
