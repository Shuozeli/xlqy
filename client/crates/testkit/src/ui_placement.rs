//! 界面缩放 placements in the UI trace (design doc decision 37).
//!
//! A placed screen view is drawn at `plane = layout * factor + offset`. Its
//! trace rects are where it is drawn on the 800x600 plane (what a controller
//! clicks), and `components.placement` maps them back to the source layout
//! that source-geometry contracts describe.

use serde::{Deserialize, Serialize};

use crate::ui_trace::{LogicalRect, UiRenderTree};

/// `plane = layout * factor + offset` for one placed view. Fixed-point like
/// `LogicalRect`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiPlacement {
    /// The placed scale in millionths (800_000 = 80%).
    pub factor_micro: i32,
    /// The offset in centipixels.
    pub offset_x: i32,
    pub offset_y: i32,
}

impl UiPlacement {
    pub fn from_f32(factor: f32, offset_x: f32, offset_y: f32) -> Self {
        Self {
            factor_micro: (factor * 1_000_000.0).round() as i32,
            offset_x: (offset_x * 100.0).round() as i32,
            offset_y: (offset_y * 100.0).round() as i32,
        }
    }

    pub fn factor(self) -> f64 {
        f64::from(self.factor_micro) / 1_000_000.0
    }

    /// A placed (drawn) rect back in the view's source layout.
    pub fn to_layout(self, rect: LogicalRect) -> LogicalRect {
        let factor = self.factor().max(1e-6);
        let position = |value: i32, offset: i32| (f64::from(value - offset) / factor).round() as i32;
        let size = |value: i32| (f64::from(value) / factor).round() as i32;
        LogicalRect {
            x: position(rect.x, self.offset_x),
            y: position(rect.y, self.offset_y),
            width: size(rect.width),
            height: size(rect.height),
        }
    }
}

impl UiRenderTree {
    /// The trace with every placed node mapped back to its source layout, so
    /// source-geometry contracts hold at every 界面缩放 step. Unplaced nodes
    /// are unchanged.
    pub fn source_layout(&self) -> Self {
        let mut layout = self.clone();
        for node in &mut layout.nodes {
            let Some(placement) = node.components.placement else {
                continue;
            };
            let map = |rect: &mut Option<LogicalRect>| {
                if let Some(value) = rect {
                    *value = placement.to_layout(*value);
                }
            };
            map(&mut node.rect);
            map(&mut node.clip_rect);
            map(&mut node.components.resolved_paint_rect);
            map(&mut node.components.resolved_hit_rect);
            node.components.placement = None;
        }
        layout
    }
}

#[cfg(test)]
#[path = "ui_placement_tests.rs"]
mod tests;
