//! Source coordinates. The window reuses the TopTen.cpp panel (window
//! (160,160), 480x224): category list on the left, entries on the right.

pub const PARENT: &str = "window.PlayerLog";
pub const WINDOW: (f32, f32, f32, f32) = (160.0, 160.0, 480.0, 224.0);
pub const CLOSE: (f32, f32, f32, f32) = (623.0, 170.0, 15.0, 15.0);
/// The panel's baked title glyphs (panel x 213..260, y 8..23) and a plain
/// stretch of the same title band (panel x 280..327) painted over them.
pub const TITLE: (f32, f32, f32, f32) = (373.0, 168.0, 47.0, 15.0);
pub const TITLE_BAND_UV: (f32, f32, f32, f32) = (280.0, 8.0, 47.0, 15.0);
pub const PANEL_SIZE: (f32, f32) = (480.0, 224.0);
/// `GpDotFont` pen of the 日志 title, centred in [`TITLE`].
pub const TITLE_TEXT: (f32, f32, f32, f32) = (384.0, 169.0, 26.0, 12.0);
/// The title glyph colour of the source panel art.
pub const TITLE_COLOR: (u8, u8, u8) = (227, 214, 182);
/// Two columns of six 14px category rows inside the left list box.
pub const CATEGORY_X: [f32; 2] = [178.0, 236.0];
pub const CATEGORY_WIDTH: f32 = 52.0;
pub const ROW_Y: f32 = 220.0;
pub const ROW_HEIGHT: f32 = 14.0;
pub const LIST: (f32, f32, f32, f32) = (302.0, 220.0, 323.0, 144.0);
pub const TIME_X: f32 = 302.0;
pub const TIME_WIDTH: f32 = 68.0;
pub const TEXT_X: f32 = 372.0;
pub const TEXT_WIDTH: f32 = 238.0;
pub const HEADING_Y: f32 = 200.0;
