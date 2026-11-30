//! Minimap search-point ring and edge direction ring.
//!
//! Source `KmSmallMap` (GameClient/Src/SmallMap.cpp):
//! * `Init` (38-44) loads `\face\目标光圈.Img` as `m_Image` and
//!   `\face\查找光圈.Img` as `m_Arrow` (exported to
//!   `assets/ui/minimap-search/`, see its manifest).
//! * `Draw` (46-77) draws the search point after the NPC/player dots and
//!   advances the shared `m_Frame` every third tick, wrapping after 16.
//! * `LocationFromCoordinate` (407-447) draws `m_Image` at the target when it
//!   is strictly inside the minimap window, then `DrawArrow` (449-521) draws
//!   `m_Arrow` frame 0 where the line from the minimap centre to the target
//!   crosses the minimap border, unless the target lies inside
//!   `PointInSmallMap` (GameMain.cpp:3627-3644).
//! * `LocationFromCoordinateAll` (393-405) is the whole-map state: the whole
//!   map is visible, so it only draws the target ring and never the arrow.
//!
//! All coordinates here are minimap-local source pixels: (0, 0) is the
//! minimap's top-left corner at source screen `(800 - width, 17)`. The source
//! draws images at `y + 15`, two pixels above the minimap's own origin.

use super::super::location::MinimapProjection;

pub(crate) const TARGET_FRAME_COUNT: u64 = 17;
pub(crate) const TARGET_FRAME_TICKS: u64 = 3;
pub(crate) const TARGET_SIZE: f32 = 200.0;
pub(crate) const TARGET_CENTER: (f32, f32) = (100.0, 100.0);
pub(crate) const DIRECTION_SIZE: f32 = 128.0;
pub(crate) const DIRECTION_CENTER: (f32, f32) = (63.0, 63.0);
/// `DrawAlpha(x, y + 15)` against the minimap top at y = 17.
const IMAGE_Y: f32 = -2.0;
/// `DrawArrow` takes the target two pixels left of the drawn ring
/// (`... - m_nSmallMapW - 2`), and its border lines sit two pixels left/up.
const ARROW_INSET: f32 = 2.0;
/// `PointInSmallMap` starts at screen y 13, four pixels above the minimap.
const HIT_TOP: f32 = -4.0;
/// The source replaces a zero divisor or slope with this value.
const EPSILON: f32 = 0.000_001;
/// SmallMap.cpp ChangeSize: a map image at most 160 px wide never leaves
/// the 160x120 state, whatever state was selected.
const SMALL_IMAGE_WIDTH: f32 = 160.0;

pub(crate) fn target_frame_path(frame: u64) -> String {
    format!("assets/ui/minimap-search/target-ring_f{frame:03}.png")
}

pub(crate) const DIRECTION_PATH: &str = "assets/ui/minimap-search/search-ring_f000.png";

/// `m_Frame` at a render time: one frame per three 40 ms source ticks.
pub(crate) fn target_frame(now_ms: u64) -> u64 {
    now_ms / (TARGET_FRAME_TICKS * xlqy_core::SOURCE_TICK_MS as u64) % TARGET_FRAME_COUNT
}

/// Whether this projection is the source whole-map state (`m_State == 2`).
pub(crate) fn is_whole_map(projection: &MinimapProjection, state: u8) -> bool {
    state == 2 && projection.image_size.0 > SMALL_IMAGE_WIDTH
}

/// The target ring's anchor (image centre), or `None` when the target is
/// outside the minimap window. The source compares integer image pixels
/// strictly against the window (`X > m_nX && X < m_nX + m_nSmallMapW`).
pub(crate) fn target_anchor(point: (f32, f32), size: (f32, f32)) -> Option<(f32, f32)> {
    let (x, y) = (point.0.floor(), point.1.floor());
    (x > 0.0 && y > 0.0 && x < size.0 && y < size.1).then_some((x, y + IMAGE_Y))
}

/// `DrawArrow(a = minimap centre, b = target)`: the direction ring's anchor
/// on the minimap border, or `None` when the target is inside the minimap
/// hit area. Follows the source's slope classification and its one-sided
/// clamps exactly; ties the source leaves undefined draw nothing.
pub(crate) fn direction_anchor(point: (f32, f32), size: (f32, f32)) -> Option<(f32, f32)> {
    let (width, height) = size;
    let (ax, ay) = ((width / 2.0).trunc(), (height / 2.0).trunc() + IMAGE_Y);
    let (bx, by) = (point.0.floor() - ARROW_INSET, point.1.floor() + IMAGE_Y);
    if bx > 0.0 && bx < width && by > HIT_TOP && by < height + HIT_TOP {
        return None;
    }
    let (left, right) = (-ARROW_INSET, width - ARROW_INSET);
    let (top, bottom) = (IMAGE_Y, height + IMAGE_Y);
    let nonzero = |value: f32| if value == 0.0 { EPSILON } else { value };
    let k = (by - ay) / nonzero(bx - ax);
    let k1 = (bottom - ay) / nonzero(left - ax);
    let k2 = (bottom - ay) / nonzero(right - ax);
    let mut anchor = None;
    if k > k1 && ax > bx && k < k2 {
        anchor = Some((left, (k * (left - bx) + by).clamp(top, bottom)));
    }
    if (k < k1 || k > k2) && ay < by {
        let x = (bottom - by) / nonzero(k) + bx;
        anchor = Some((x.max(left), bottom));
    }
    if k < k2 && k > k1 && ax < bx {
        anchor = Some((right, (k * (right - bx) + by).min(bottom)));
    }
    if (k < k1 || k > k2) && ay > by {
        let x = (top - by) / nonzero(k) + bx;
        anchor = Some((x.min(right), top));
    }
    // `DrawAlpha(int, int)` truncates the float edge point.
    anchor.map(|(x, y)| (x.trunc(), y.trunc()))
}

/// Both rings for one search point in a projection.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SearchMarks {
    pub target: Option<(f32, f32)>,
    pub direction: Option<(f32, f32)>,
}

pub(crate) fn search_marks(
    projection: &MinimapProjection,
    state: u8,
    world_point: (f32, f32),
) -> SearchMarks {
    let point = projection.point(world_point);
    SearchMarks {
        target: target_anchor(point, projection.size),
        direction: (!is_whole_map(projection, state))
            .then(|| direction_anchor(point, projection.size))
            .flatten(),
    }
}
