//! Placement and size of the in-game HUD chat + system log window.

use super::system_box;

/// The free part of the 800×600 screen: under the top bar, above the bottom one.
pub const FREE: (f32, f32, f32, f32) = (0.0, 18.0, 800.0, 535.0);

/// Source pixel geometry shared with the HUD chat renderer.
pub const LINE_HEIGHT: f32 = 14.0;
pub const SCROLLBAR_WIDTH: f32 = 11.0;
/// Space reserved above the first chat row for the top drag/resize handles.
pub const TOP_CHROME: f32 = 12.0;

/// Draggable/resizable placement of the in-game HUD chat window in 800×600
/// source pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HudChatPlace {
    /// Left edge of the scrollbar (`0.0` by default).
    pub x: f32,
    /// Bottom edge of the system log (or chat when hidden), resting on
    /// top of the bottom bar (`535.0` by default).
    pub bottom: f32,
    /// Text column width (`480.0` by default; scrollbar adds `SCROLLBAR_WIDTH`).
    pub width: f32,
    /// Visible rows of the chat log (`7` by default).
    pub chat_rows: u8,
}

impl Default for HudChatPlace {
    fn default() -> Self {
        Self {
            x: 0.0,
            bottom: FREE.3,
            width: 480.0,
            chat_rows: 7,
        }
    }
}

impl HudChatPlace {
    pub const MIN_WIDTH: f32 = 240.0;
    pub const MAX_WIDTH: f32 = 780.0;
    pub const MIN_CHAT_ROWS: u8 = 3;
    pub const MAX_CHAT_ROWS: u8 = 16;

    /// Source x of the right edge of the text column.
    pub fn right_edge(self) -> f32 {
        self.x + SCROLLBAR_WIDTH + self.width
    }

    /// Source y where the chat rows end (1px above the system log).
    pub fn chat_bottom(self, effective_system_rows: u8) -> f32 {
        self.bottom - f32::from(effective_system_rows) * LINE_HEIGHT - 1.0
    }

    /// Source y where the first chat row begins.
    pub fn chat_top(self, effective_system_rows: u8) -> f32 {
        self.chat_bottom(effective_system_rows) - f32::from(self.chat_rows) * LINE_HEIGHT
    }

    /// Source y where the first system-log row begins.
    pub fn system_top(self, system_rows: u8) -> f32 {
        self.bottom - f32::from(system_rows) * LINE_HEIGHT
    }

    /// Total vertical span from the top chrome handle down to `bottom`.
    pub fn total_height(self, effective_system_rows: u8) -> f32 {
        f32::from(effective_system_rows) * LINE_HEIGHT
            + 1.0
            + f32::from(self.chat_rows) * LINE_HEIGHT
            + TOP_CHROME
    }

    /// Clamped strictly inside `FREE = (0, 18, 800, 535)`.
    pub fn clamped(self, effective_system_rows: u8) -> Self {
        self.fitted(effective_system_rows, 1.0)
    }

    /// Clamped inside `FREE`, accounting for `ui_scale` when enlarged above 1.0
    /// under `place_chat_log()`'s `(0, 535)` bottom-left anchor.
    pub fn fitted(self, effective_system_rows: u8, ui_scale: f32) -> Self {
        let scale = ui_scale.max(1.0);
        let (left, top, right, bottom_limit) = FREE;
        let max_right = (right / scale).max(SCROLLBAR_WIDTH + Self::MIN_WIDTH);
        let top_limit = bottom_limit - (bottom_limit - top) / scale;
        let max_width = Self::MAX_WIDTH.min((max_right - left - SCROLLBAR_WIDTH).max(Self::MIN_WIDTH));
        let width = self.width.clamp(Self::MIN_WIDTH, max_width);
        let avail_chat_h =
            (bottom_limit - top_limit) - f32::from(effective_system_rows) * LINE_HEIGHT - 1.0 - TOP_CHROME;
        let max_rows_fit = ((avail_chat_h / LINE_HEIGHT).floor() as i32)
            .clamp(i32::from(Self::MIN_CHAT_ROWS), i32::from(Self::MAX_CHAT_ROWS)) as u8;
        let chat_rows = self.chat_rows.clamp(Self::MIN_CHAT_ROWS, max_rows_fit);
        let probe = Self {
            x: self.x,
            bottom: self.bottom,
            width,
            chat_rows,
        };
        let total_h = probe.total_height(effective_system_rows);
        let max_x = (max_right - SCROLLBAR_WIDTH - width).max(left);
        let min_bottom = (top_limit + total_h).min(bottom_limit);
        Self {
            x: self.x.clamp(left, max_x),
            bottom: self.bottom.clamp(min_bottom, bottom_limit),
            width,
            chat_rows,
        }
    }

    /// Dragged by `(dx, dy)` in source pixels.
    pub fn moved(self, (dx, dy): (f32, f32), effective_system_rows: u8, ui_scale: f32) -> Self {
        Self {
            x: self.x + dx,
            bottom: self.bottom + dy,
            ..self
        }
        .fitted(effective_system_rows, ui_scale)
    }

    /// Resize from the scrollbar side without moving the opposite edge.
    pub fn resized_left(self, dx: f32, system_rows: u8, scale: f32) -> Self {
        let base = self.fitted(system_rows, scale);
        let span = base.x + base.width;
        let width = (base.width - dx).clamp(Self::MIN_WIDTH, Self::MAX_WIDTH.min(span));
        Self { x: span - width, width, ..base }
    }

    /// Right edge dragged by `dx` in source pixels while keeping `x` anchored.
    pub fn resized_width(self, dx: f32, effective_system_rows: u8, ui_scale: f32) -> Self {
        let scale = ui_scale.max(1.0);
        let max_right = (FREE.2 / scale).max(SCROLLBAR_WIDTH + Self::MIN_WIDTH);
        let max_width_here = Self::MAX_WIDTH
            .min((max_right - self.x - SCROLLBAR_WIDTH).max(Self::MIN_WIDTH));
        Self {
            width: (self.width + dx).clamp(Self::MIN_WIDTH, max_width_here),
            ..self
        }
        .fitted(effective_system_rows, ui_scale)
    }

    /// Top edge resized to `chat_rows` while keeping `x`, `bottom`, and `width`
    /// anchored (capped so the top chrome never crosses `FREE.1`).
    pub fn with_chat_rows(
        self,
        chat_rows: u8,
        effective_system_rows: u8,
        ui_scale: f32,
    ) -> Self {
        let scale = ui_scale.max(1.0);
        let top_limit = FREE.3 - (FREE.3 - FREE.1) / scale;
        let max_h_here = (self.chat_bottom(effective_system_rows) - TOP_CHROME - top_limit).max(0.0);
        let max_rows_here = ((max_h_here / LINE_HEIGHT).floor() as i32)
            .clamp(i32::from(Self::MIN_CHAT_ROWS), i32::from(Self::MAX_CHAT_ROWS)) as u8;
        Self {
            chat_rows: chat_rows.clamp(Self::MIN_CHAT_ROWS, max_rows_here),
            ..self
        }
        .fitted(effective_system_rows, ui_scale)
    }

    /// Top-right corner dragged: simultaneously adjusts `width` (keeping `x`
    /// anchored) and `chat_rows` (keeping `bottom` anchored).
    pub fn resized_top_right(
        self,
        dx: f32,
        chat_rows: u8,
        effective_system_rows: u8,
        ui_scale: f32,
    ) -> Self {
        self.resized_width(dx, effective_system_rows, ui_scale)
            .with_chat_rows(chat_rows, effective_system_rows, ui_scale)
    }

    pub(super) fn encode(self) -> String {
        format!(
            "{},{},{},{}",
            self.x.round() as i32,
            self.bottom.round() as i32,
            self.width.round() as i32,
            self.chat_rows,
        )
    }

    pub(super) fn decode(stored: &str) -> Option<Self> {
        let mut parts = stored.split(',');
        let x: i32 = parts.next()?.parse().ok()?;
        let bottom: i32 = parts.next()?.parse().ok()?;
        let width: i32 = parts.next()?.parse().ok()?;
        let chat_rows: u8 = parts.next()?.parse().ok()?;
        if parts.next().is_some() {
            return None;
        }
        Some(
            Self {
                x: x as f32,
                bottom: bottom as f32,
                width: width as f32,
                chat_rows,
            }
            .clamped(system_box::MIN_ROWS),
        )
    }
}
