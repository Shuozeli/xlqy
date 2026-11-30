//! The letterboxed 800x600 source plane every screen view draws into, and
//! the 界面缩放 placements derived from it (design doc decision 37).
//!
//! Every view keeps writing source coordinates. A placed plane maps them with
//! `screen = letterbox_origin + (target + (p - anchor) * m) * letterbox_scale`:
//! the view's anchor point (a plane edge, a bar edge or the view's own
//! centre) lands on its target and the view is drawn `m` times the source
//! size. Text is laid out at the placed scale, so it stays crisp, and every
//! pointer conversion inside a view inverts the same plane.
use bevy_egui::egui;

use super::{SOURCE_HEIGHT, SOURCE_WIDTH};

/// `(x, y, width, height)` in source-plane pixels.
pub type SourceRect = (f32, f32, f32, f32);

/// Bottom of the 800x18 top status bar (`Menu.cpp`).
pub const TOP_BAR_HEIGHT: f32 = 18.0;
/// Top of the 800x65 bottom status panel (`Status.cpp`).
pub const BOTTOM_BAR_TOP: f32 = 535.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SourcePlane {
    pub origin: egui::Pos2,
    pub scale: f32,
    /// The whole letterboxed plane on screen, whatever this plane's placement.
    pub rect: egui::Rect,
    /// Screen pixels per source pixel of the unplaced (100%) plane.
    base_scale: f32,
    /// The player's 界面缩放 factor (1.0 = source size).
    ui_scale: f32,
}

impl SourcePlane {
    pub fn from_viewport(viewport: egui::Rect) -> Self {
        // One letterbox rule for the egui plane and the world camera.
        let scale = crate::game_ui::root::logical_scale(viewport.width(), viewport.height());
        let size = egui::vec2(SOURCE_WIDTH * scale, SOURCE_HEIGHT * scale);
        let origin = viewport.center() - size * 0.5;
        Self {
            origin,
            scale,
            rect: egui::Rect::from_min_size(origin, size),
            base_scale: scale,
            ui_scale: 1.0,
        }
    }

    /// The same unplaced plane carrying the player's 界面缩放 factor, which
    /// every `place_*` call applies.
    pub fn with_ui_scale(self, ui_scale: f32) -> Self {
        Self {
            ui_scale: ui_scale.clamp(0.25, 4.0),
            ..self.base()
        }
    }

    /// The unplaced 100% plane (world mapping, full-plane backdrops).
    pub fn base(self) -> Self {
        Self {
            origin: self.rect.min,
            scale: self.base_scale,
            ..self
        }
    }

    pub fn ui_scale(self) -> f32 {
        self.ui_scale
    }

    /// Whether this plane is the unplaced 100% plane.
    pub fn is_base(self) -> bool {
        self.origin == self.rect.min && self.scale == self.base_scale
    }

    pub fn rect(&self, x: f32, y: f32, width: f32, height: f32) -> egui::Rect {
        egui::Rect::from_min_size(
            self.origin + egui::vec2(x * self.scale, y * self.scale),
            egui::vec2(width * self.scale, height * self.scale),
        )
    }

    pub fn source_rect(&self, rect: egui::Rect) -> SourceRect {
        (
            (rect.min.x - self.origin.x) / self.scale,
            (rect.min.y - self.origin.y) / self.scale,
            rect.width() / self.scale,
            rect.height() / self.scale,
        )
    }

    /// A screen point in this plane's source coordinates.
    pub fn source_point(&self, point: egui::Pos2) -> (f32, f32) {
        (
            (point.x - self.origin.x) / self.scale,
            (point.y - self.origin.y) / self.scale,
        )
    }

    /// A rect in this plane's source coordinates, expressed in the unplaced
    /// 800x600 plane: what the UI trace reports, so a controller that maps a
    /// trace rect onto the letterbox clicks the control where it is drawn.
    pub fn to_base(&self, (x, y, width, height): SourceRect) -> SourceRect {
        if self.is_base() {
            return (x, y, width, height);
        }
        self.base().source_rect(self.rect(x, y, width, height))
    }

    /// `base = local * factor + offset` for this placement, or `None` for the
    /// unplaced plane.
    pub fn placement(&self) -> Option<(f32, (f32, f32))> {
        (!self.is_base()).then(|| {
            (
                self.scale / self.base_scale,
                (
                    (self.origin.x - self.rect.min.x) / self.base_scale,
                    (self.origin.y - self.rect.min.y) / self.base_scale,
                ),
            )
        })
    }

    /// The scale the two 800-wide status bars use: they shrink with the UI
    /// but cannot grow past the plane width, so above 100% they stay at the
    /// source size.
    pub fn bar_scale(self) -> f32 {
        self.ui_scale.min(1.0)
    }

    /// The plane with source point `anchor` drawn at base point `target`,
    /// `factor` times the source size.
    pub fn anchored(self, anchor: (f32, f32), target: (f32, f32), factor: f32) -> Self {
        let base = self.base();
        if factor == 1.0 && anchor == target {
            return base;
        }
        Self {
            origin: base.rect.min
                + egui::vec2(
                    (target.0 - anchor.0 * factor) * base.base_scale,
                    (target.1 - anchor.1 * factor) * base.base_scale,
                ),
            scale: base.base_scale * factor,
            ..base
        }
    }

    /// `anchored`, shifted so `bounds` (in source coordinates) stays inside
    /// the plane, and shrunk first when it is larger than the plane.
    pub fn anchored_within(
        self,
        bounds: SourceRect,
        anchor: (f32, f32),
        target: (f32, f32),
        factor: f32,
    ) -> Self {
        if factor == 1.0 && anchor == target {
            // The source size keeps the source placement, overflow included.
            return self.base();
        }
        let (x, y, width, height) = bounds;
        let factor = factor
            .min(SOURCE_WIDTH / width.max(1.0))
            .min(SOURCE_HEIGHT / height.max(1.0));
        let shift = |start: f32, size: f32, anchor: f32, target: f32, limit: f32| {
            let placed = target + (start - anchor) * factor;
            if placed < 0.0 {
                -placed
            } else if placed + size * factor > limit {
                limit - (placed + size * factor)
            } else {
                0.0
            }
        };
        let target = (
            target.0 + shift(x, width, anchor.0, target.0, SOURCE_WIDTH),
            target.1 + shift(y, height, anchor.1, target.1, SOURCE_HEIGHT),
        );
        self.anchored(anchor, target, factor)
    }

    /// 800x18 top status bar: centred on the top edge.
    pub fn place_top_bar(self) -> Self {
        let centre = (SOURCE_WIDTH * 0.5, 0.0);
        self.anchored(centre, centre, self.bar_scale())
    }

    /// 800x65 bottom status panel and everything on or popping from it:
    /// centred on the bottom edge.
    pub fn place_bottom_bar(self) -> Self {
        let centre = (SOURCE_WIDTH * 0.5, SOURCE_HEIGHT);
        self.anchored(centre, centre, self.bar_scale())
    }

    /// Top-left HUD (status effects): the left edge, under the top bar.
    pub fn place_top_left(self) -> Self {
        let under_bar = (0.0, TOP_BAR_HEIGHT * self.bar_scale());
        self.anchored((0.0, TOP_BAR_HEIGHT), under_bar, self.ui_scale)
    }

    /// Top-right HUD (minimap, activity shortcuts, team list, daily
    /// tracker): the right edge, under the top bar.
    pub fn place_top_right(self) -> Self {
        let under_bar = (SOURCE_WIDTH, TOP_BAR_HEIGHT * self.bar_scale());
        self.anchored((SOURCE_WIDTH, TOP_BAR_HEIGHT), under_bar, self.ui_scale)
    }

    /// Chat log (and its sender menu): the left edge, standing on the bottom
    /// panel.
    pub fn place_chat_log(self) -> Self {
        let on_bar = (0.0, SOURCE_HEIGHT - (SOURCE_HEIGHT - BOTTOM_BAR_TOP) * self.bar_scale());
        self.anchored((0.0, BOTTOM_BAR_TOP), on_bar, self.ui_scale)
    }

    /// A menu or popup opened at a source point: that point stays under the
    /// cursor and the popup is kept inside the plane.
    pub fn place_at(self, bounds: SourceRect) -> Self {
        let corner = (bounds.0, bounds.1);
        self.anchored_within(bounds, corner, corner, self.ui_scale)
    }

    /// A window at source rect `window`. Each axis keeps the edge the source
    /// window touches: the left/right plane edge, the top bar's bottom edge
    /// or the bottom panel's top edge; on an axis it touches neither, the
    /// window keeps its own centre. The result is clamped inside the plane,
    /// so 120% never pushes a window off-screen.
    pub fn place_window(self, window: SourceRect) -> Self {
        let (x, y, width, height) = window;
        if self.ui_scale == 1.0 || (width >= SOURCE_WIDTH - 2.0 && height >= SOURCE_HEIGHT - 2.0) {
            // Full-plane sheets (world map, help pages, backdrops) keep
            // covering the plane.
            return self.base();
        }
        let bar = self.bar_scale();
        let (anchor_x, target_x) = if x <= 1.0 {
            (0.0, 0.0)
        } else if x + width >= SOURCE_WIDTH - 2.0 {
            (SOURCE_WIDTH, SOURCE_WIDTH)
        } else {
            let centre = x + width * 0.5;
            (centre, centre)
        };
        let (anchor_y, target_y) = if y <= 1.0 {
            (0.0, 0.0)
        } else if (TOP_BAR_HEIGHT - 1.0..=TOP_BAR_HEIGHT + 2.0).contains(&y) {
            (TOP_BAR_HEIGHT, TOP_BAR_HEIGHT * bar)
        } else if y + height >= BOTTOM_BAR_TOP - 6.0 && y + height <= BOTTOM_BAR_TOP + 4.0 {
            let bar_top = SOURCE_HEIGHT - (SOURCE_HEIGHT - BOTTOM_BAR_TOP) * bar;
            (BOTTOM_BAR_TOP, bar_top)
        } else if y + height >= SOURCE_HEIGHT - 1.0 {
            (SOURCE_HEIGHT, SOURCE_HEIGHT)
        } else {
            let centre = y + height * 0.5;
            (centre, centre)
        };
        self.anchored_within(window, (anchor_x, anchor_y), (target_x, target_y), self.ui_scale)
    }

    /// A window the player drags (仙侣助手): always about its own centre, so
    /// the anchor never changes while it moves and a drag stays 1:1 with the
    /// pointer at every 界面缩放 step (`place_window`'s edge and bar bands
    /// would make it jump). Clamped inside the plane like `place_window`.
    pub fn place_movable_window(self, window: SourceRect) -> Self {
        let (x, y, width, height) = window;
        let centre = (x + width * 0.5, y + height * 0.5);
        self.anchored_within(window, centre, centre, self.ui_scale)
    }
}

#[cfg(test)]
#[path = "source_plane_tests.rs"]
mod tests;
