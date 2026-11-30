//! `GpDotFont->DrawText(.., TRUE)` labels painted over source icons: quick-bar
//! hotkeys, skill levels, buff timers and item quantities.
//!
//! Every caller in the original passes a top-left pen position (no centring)
//! and `bOutLine = TRUE`, so the label is the 12px dot font with its black
//! outline at an exact source pixel.
use bevy_egui::egui;
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

use crate::screen_ui::{frame::ScreenFrame, source_text};

/// Height of one GpDotFont line (`FONT_HEIGHT`, KmDotFont.h:14).
pub const LINE: f32 = 12.0;
/// ASCII advance of GpDotFont (`nOffs += 6`, KmDotFont.cpp:207).
const ASCII_ADVANCE: f32 = 6.0;

/// Expand a 16-bit RGB565 source colour the way the 565 surface displays it.
pub const fn rgb565(value: u16) -> egui::Color32 {
    let r = ((value >> 11) & 0x1f) as u8;
    let g = ((value >> 5) & 0x3f) as u8;
    let b = (value & 0x1f) as u8;
    egui::Color32::from_rgb(
        (r << 3) | (r >> 2),
        (g << 2) | (g >> 4),
        (b << 3) | (b >> 2),
    )
}

/// `0xfff0`: quick-bar hotkey labels (Status.cpp:393, 408).
pub const HOTKEY: egui::Color32 = rgb565(0xfff0);
/// `0xffff`: item stack quantity (KmItem.cpp:315).
pub const QUANTITY: egui::Color32 = rgb565(0xffff);
/// `GpRGB(0, 255, 0)`: skill level / buff timer (KmSkill.cpp:161, 245).
pub const SKILL_NUMBER: egui::Color32 = egui::Color32::from_rgb(0, 255, 0);
/// `GpRGB(255, 255, 255)`: level of a skill whose prerequisite is unmet
/// (KmSkill.cpp:169-172).
pub const SKILL_NUMBER_UNMET: egui::Color32 = egui::Color32::WHITE;

/// Pen position of a number right-aligned in the bottom-right of an icon box:
/// `X + W - strlen * 6, Y + H - 12` (KmSkill.cpp:197, 249; KmItem.cpp:314).
pub fn bottom_right(left: f32, top: f32, width: f32, height: f32, value: &str) -> (f32, f32) {
    (
        left + width - value.len() as f32 * ASCII_ADVANCE,
        top + height - LINE,
    )
}

/// Paint `value` with its pen at source `(x, y)` and record the text node at
/// its real glyph extent.
#[allow(clippy::too_many_arguments)]
pub fn paint(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    parent: &str,
    role: &str,
    value: &str,
    (x, y): (f32, f32),
    color: egui::Color32,
) {
    let origin = frame.rect(x, y, 0.0, 0.0).min;
    let size = source_text::paint(ui, frame.plane, origin, &[(value, color)]);
    frame.record(
        id,
        parent,
        UiNodeKind::Text,
        (x, y, source_text::width(value), LINE),
        vec![UiPaintTrace::Text {
            value: value.into(),
            role: role.into(),
            font_size_centi: 1200,
            color: hex(color),
        }],
        None,
    );
    frame.observe_text(id, value, LINE, size);
}

pub fn hex(color: egui::Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkey_colour_expands_source_rgb565() {
        // Arrange
        let source = 0xfff0;
        // Act
        let color = rgb565(source);
        // Assert
        assert_eq!(hex(color), "#ffff84");
    }

    #[test]
    fn numbers_right_align_by_digit_count() {
        // Arrange: KmSkill::Draw for a 30x30 icon at (40, 90).
        let (one, two) = ("7", "12");
        // Act
        let (one, two) = (
            bottom_right(40.0, 90.0, 30.0, 30.0, one),
            bottom_right(40.0, 90.0, 30.0, 30.0, two),
        );
        // Assert
        assert_eq!(one, (64.0, 108.0));
        assert_eq!(two, (58.0, 108.0));
    }
}
