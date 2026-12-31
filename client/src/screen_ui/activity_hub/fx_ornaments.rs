//! Apple iOS–style micro-components: SF reward status badges, colored squircle
//! app icons, crisp tactile touch highlight, and Dynamic Island top capsule toast.

use bevy_egui::egui::{self, Align2, Color32, CornerRadius, Pos2, Rect, Stroke, StrokeKind};

use super::fx::{paint_drop_shadow, paint_glass_surface, spring_ease};
use super::theme::{
    self, IOS_BLUE, IOS_GREEN, IOS_ORANGE, ISLAND_BG, LABEL, LABEL_2, PILL_NEUTRAL,
};

/// Minimal Apple-style circular reward status badge (green check / amber gift / muted dot).
pub fn paint_reward_glyph(
    painter: &egui::Painter,
    center: Pos2,
    r: f32,
    claimed: bool,
    claimable: bool,
) {
    if claimed {
        painter.circle_filled(center, r, IOS_GREEN);
        theme::paint_checkmark(painter, center, r * 0.65, Color32::WHITE);
    } else if claimable {
        painter.circle_filled(center, r, IOS_ORANGE);
        // Crisp white gift glyph inside amber circle
        let b = Rect::from_center_size(Pos2::new(center.x, center.y + r * 0.08), egui::vec2(r * 0.92, r * 0.78));
        let st = Stroke::new((r * 0.18).max(1.0), Color32::WHITE);
        painter.rect_stroke(b, CornerRadius::same(1), st, StrokeKind::Middle);
        painter.line_segment([Pos2::new(center.x, b.top() - r * 0.14), Pos2::new(center.x, b.bottom())], st);
        painter.line_segment([Pos2::new(b.left(), center.y + r * 0.04), Pos2::new(b.right(), center.y + r * 0.04)], st);
    } else {
        painter.circle_filled(center, r, PILL_NEUTRAL);
        painter.circle_stroke(center, r * 0.36, Stroke::new(1.1, LABEL_2));
    }
}

/// iOS Settings / App Icon colored squircle badge (`r = size * 0.27`).
pub fn paint_squircle_icon(
    painter: &egui::Painter,
    rect: Rect,
    bg: Color32,
    glyph_draw: impl FnOnce(&egui::Painter, Pos2, f32),
) {
    let rad = (rect.height() * 0.28).clamp(3.0, 9.0);
    let cr = CornerRadius::same(rad.round() as u8);
    painter.rect_filled(rect, cr, bg);
    painter.rect_stroke(
        rect,
        cr,
        Stroke::new(0.9, theme::rgba(246, 213, 138, 112)),
        StrokeKind::Inside,
    );
    // Subtle top burnished-gold highlight line
    let inset = (rad * 0.7).max(2.0);
    if rect.width() > inset * 2.0 + 2.0 {
        painter.line_segment(
            [Pos2::new(rect.left() + inset, rect.top() + 0.8), Pos2::new(rect.right() - inset, rect.top() + 0.8)],
            Stroke::new(1.0, theme::rgba(255, 232, 164, 96)),
        );
    }
    glyph_draw(painter, rect.center(), rect.height() * 0.28);
}

/// Crisp, ultra-clean 0.32s Apple tactile press highlight (desaturated monochrome/sage).
pub fn paint_touch_ripple(painter: &egui::Painter, origin: Pos2, age_secs: f32, is_green: bool) {
    if !(0.0..0.34).contains(&age_secs) {
        return;
    }
    let t = (age_secs / 0.34).clamp(0.0, 1.0);
    let ease = 1.0 - (1.0 - t).powi(3);
    let fade = (1.0 - t).powi(2);
    let (r, g, b) = if is_green { (92, 208, 154) } else { (246, 204, 102) };
    painter.circle_filled(origin, 6.0 + ease * 15.0, theme::rgba(r, g, b, (44.0 * fade) as u8));
    painter.circle_stroke(origin, 8.0 + ease * 18.0, Stroke::new(1.3, theme::rgba(r, g, b, (140.0 * fade) as u8)));
}

/// Iconic iPhone Dynamic Island top capsule notification pill with spring slide-down!
pub fn paint_dynamic_island_toast(
    painter: &egui::Painter,
    top_anchor: Pos2,
    text: &str,
    age_secs: f32,
    is_green: bool,
    scale: f32,
) {
    if text.is_empty() || !(0.0..1.65).contains(&age_secs) {
        return;
    }
    let (slide, alpha_f) = if age_secs < 0.26 {
        let e = spring_ease(age_secs / 0.26);
        (e, (age_secs / 0.12).clamp(0.0, 1.0))
    } else if age_secs > 1.30 {
        let out = ((age_secs - 1.30) / 0.35).clamp(0.0, 1.0);
        (1.0 - out * out, 1.0 - out)
    } else {
        (1.0, 1.0)
    };

    let h = 24.0 * scale;
    let w = ((text.chars().count() as f32) * 10.6 + 42.0) * scale;
    let center = Pos2::new(top_anchor.x, top_anchor.y + slide * 18.0 * scale);
    let rect = Rect::from_center_size(center, egui::vec2(w, h));
    let rad = h * 0.5;

    if alpha_f > 0.25 {
        paint_drop_shadow(painter, rect, rad, 5.0 * scale * alpha_f);
    }
    let fill = theme::rgba(ISLAND_BG.r(), ISLAND_BG.g(), ISLAND_BG.b(), (246.0 * alpha_f) as u8);
    let edge = theme::rgba(214, 176, 98, (148.0 * alpha_f) as u8);
    let spec = theme::rgba(248, 222, 150, (124.0 * alpha_f) as u8);
    paint_glass_surface(painter, rect, rad, fill, edge, spec, 1.0);

    // Filled Apple status circle (green checkmark or blue/amber confirmation dot)
    let badge_pos = Pos2::new(rect.left() + 13.0 * scale, rect.center().y);
    let badge_col = if is_green { IOS_GREEN } else { IOS_BLUE };
    let bc = theme::rgba(badge_col.r(), badge_col.g(), badge_col.b(), (255.0 * alpha_f) as u8);
    painter.circle_filled(badge_pos, 6.2 * scale, bc);
    theme::paint_checkmark(
        painter,
        badge_pos,
        4.2 * scale,
        theme::rgba(255, 255, 255, (255.0 * alpha_f) as u8),
    );

    painter.text(
        Pos2::new(rect.left() + 25.0 * scale, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        crate::screen_ui::fonts::modern((10.5 * scale).max(9.5)),
        theme::rgba(LABEL.r(), LABEL.g(), LABEL.b(), (255.0 * alpha_f) as u8),
    );
}
