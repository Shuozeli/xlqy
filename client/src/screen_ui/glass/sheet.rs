//! The 活动中心 glass sheet: the dark translucent window surface, its title
//! and subtitle, the optional squircle app icon and the circular × at a
//! fixed place in the top-right corner.

use bevy_egui::egui::{self, Align2, Color32, Pos2};
use xlqy_core::guide_links::GuideTopic;
use xlqy_core::UiEvent;

use super::controls::{self, Place, SourceRect};
use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::guide_link;

/// Paint the sheet's shadow, obsidian-jade surface, and gilded Xianxia corner trim over `src`.
pub(crate) fn paint_sheet(ui: &egui::Ui, frame: &ScreenFrame<'_>, src: SourceRect) {
    let s = frame.plane.scale;
    let rect = frame.rect(src.0, src.1, src.2, src.3);
    fx::paint_drop_shadow(ui.painter(), rect, 16.0 * s, 11.0 * s);
    fx::paint_glass_surface(
        ui.painter(),
        rect,
        16.0 * s,
        theme::SHEET_BG,
        theme::GLASS_EDGE,
        theme::GLASS_SPECULAR,
        1.25,
    );
    fx::paint_xianxia_corners(ui.painter(), rect, s);
}

/// Paints a monochrome glyph centred at a point with a radius and colour.
pub(crate) type Glyph = fn(&egui::Painter, Pos2, f32, Color32);

/// The header of a sheet at `window`.
pub(crate) struct Header<'a> {
    pub parent: &'a str,
    pub window: SourceRect,
    pub icon: Option<Glyph>,
    pub title: &'a str,
    pub subtitle: (&'a str, Color32),
    pub close_id: &'a str,
    pub close: UiEvent,
    /// What the 「?」 behind the title opens; `None` for no 「?」.
    pub guide: Option<GuideTopic>,
}

/// The source rectangle of a sheet's × (the same place on every sheet).
pub(crate) fn close_rect(window: SourceRect) -> SourceRect {
    (window.0 + window.2 - 34.0, window.1 + 14.0, 22.0, 22.0)
}

/// Title, subtitle and × of a sheet; the content starts 48 below its top.
pub(crate) fn header(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, header: Header<'_>) {
    let (wx, wy, ww, _) = header.window;
    let text_x = match header.icon {
        Some(glyph) => {
            let icon = frame.rect(wx + 14.0, wy + 12.0, 26.0, 26.0);
            fx::paint_squircle_icon(ui.painter(), icon, theme::IOS_INDIGO, |p, c, r| {
                glyph(p, c, r * 0.95, theme::GOLD_TITLE);
            });
            wx + 48.0
        }
        None => wx + 16.0,
    };
    let width = ww - (text_x - wx) - 44.0;
    controls::text(ui, frame, (text_x, wy + 11.0, width, 16.0), (header.title, 14.0, theme::GOLD_TITLE), Align2::LEFT_CENTER);
    if let Some(topic) = header.guide {
        let title_src = (text_x, wy + 11.0, width, 16.0);
        guide_link::after_title(ui, frame, header.parent, topic, title_src, (header.title, 14.0));
    }
    let (subtitle, color) = header.subtitle;
    controls::text(ui, frame, (text_x, wy + 27.0, width, 13.0), (subtitle, 9.5, color), Align2::LEFT_CENTER);
    // Subtle burnished-gold header divider hairline
    let sep = frame.rect(wx + 14.0, wy + 43.0, ww - 28.0, 1.0);
    ui.painter().line_segment(
        [Pos2::new(sep.left(), sep.top()), Pos2::new(sep.right(), sep.top())],
        egui::Stroke::new(0.85, theme::SEPARATOR),
    );
    let place = Place { parent: header.parent, id: header.close_id, src: close_rect(header.window) };
    controls::close_button(ui, frame, place, header.close);
}
