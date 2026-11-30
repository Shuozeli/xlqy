//! Modern Apple Pro / Titanium Dark Vibrancy palette ("visionOS Dark Glass Lite"):
//! 90% calm neutral graphite & platinum, with restrained desaturated accents
//! (sage, steel-blue, warm sand, muted coral) — zero blur, zero neon, zero PNGs.

use std::f32::consts::{FRAC_PI_2, TAU};

use bevy_egui::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, StrokeKind};
use xlqy_core::activity_shortcuts::ActivityShortcut;

/// True premultiplied RGBA helper so translucent borders & fills never render
/// as super-additive white in egui's premultiplied pipeline.
pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_premultiplied(
        ((r as u16 * a as u16 + 127) / 255) as u8,
        ((g as u16 * a as u16 + 127) / 255) as u8,
        ((b as u16 * a as u16 + 127) / 255) as u8,
        a,
    )
}

// Apple Titanium Dark 3-tier translucent graphite hierarchy (zero-blur vibrancy)
pub const SHEET_BG: Color32 = rgba(24, 25, 28, 234);
pub const HUD_GLASS: Color32 = rgba(28, 29, 34, 222);
pub const HUD_GLASS_HOVER: Color32 = rgba(46, 47, 54, 232);
pub const HUD_GLASS_ACTIVE: Color32 = rgba(74, 76, 86, 240);
pub const CARD_BG: Color32 = rgba(38, 39, 44, 226);
pub const CARD_HOVER: Color32 = rgba(50, 51, 58, 234);
pub const WELL_BG: Color32 = rgba(16, 17, 20, 214);
pub const THUMB_BG: Color32 = rgba(70, 72, 80, 242);
pub const PILL_NEUTRAL: Color32 = rgba(54, 55, 62, 224);
pub const ISLAND_BG: Color32 = rgba(14, 15, 18, 244);

// Apple Pro Monochrome Primary CTA (crisp platinum capsule + dark ink text)
pub const CTA_BG: Color32 = Color32::from_rgb(228, 229, 234);
pub const CTA_TEXT: Color32 = Color32::from_rgb(20, 21, 25);

// Optical glass rims & hairline separators (1px specular edge fakes glass cheaply)
pub const GLASS_EDGE: Color32 = rgba(255, 255, 255, 24);
pub const GLASS_SPECULAR: Color32 = rgba(255, 255, 255, 56);
pub const CARD_EDGE: Color32 = rgba(255, 255, 255, 14);
pub const CARD_SPECULAR: Color32 = rgba(255, 255, 255, 28);
pub const SEPARATOR: Color32 = rgba(255, 255, 255, 18);

// Restrained Desaturated Pro Accents (calm Morandi / Titanium tones — zero neon)
pub const IOS_BLUE: Color32 = Color32::from_rgb(112, 152, 194);
pub const IOS_BLUE_SOFT: Color32 = rgba(112, 152, 194, 34);

pub const IOS_GREEN: Color32 = Color32::from_rgb(102, 166, 132);
pub const IOS_GREEN_SOFT: Color32 = rgba(102, 166, 132, 32);
pub const IOS_GREEN_RING: Color32 = rgba(102, 166, 132, 98);

pub const IOS_ORANGE: Color32 = Color32::from_rgb(202, 170, 114);
pub const IOS_ORANGE_SOFT: Color32 = rgba(202, 170, 114, 34);

pub const IOS_RED: Color32 = Color32::from_rgb(186, 98, 94);
pub const IOS_RED_SOFT: Color32 = rgba(186, 98, 94, 34);

pub const IOS_PURPLE: Color32 = Color32::from_rgb(148, 132, 174);
pub const IOS_PURPLE_SOFT: Color32 = rgba(148, 132, 174, 32);

pub const IOS_TEAL: Color32 = Color32::from_rgb(114, 164, 174);
pub const IOS_TEAL_SOFT: Color32 = rgba(114, 164, 174, 32);

pub const IOS_INDIGO: Color32 = Color32::from_rgb(86, 94, 122);

// Neutral Titanium Typography Hierarchy
pub const LABEL: Color32 = Color32::from_rgb(236, 237, 240);
pub const LABEL_2: Color32 = Color32::from_rgb(148, 150, 158);
pub const LABEL_3: Color32 = Color32::from_rgb(98, 100, 108);

/// Apple Watch–style Activity Ring with smooth rounded endcaps starting at 12 o'clock.
pub fn paint_activity_ring(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    ratio: f32,
    stroke_w: f32,
    color: Color32,
) {
    let track = rgba(255, 255, 255, 26);
    painter.circle_stroke(center, radius, Stroke::new(stroke_w, track));
    let ratio = ratio.clamp(0.0, 1.0);
    if ratio <= 0.005 {
        return;
    }
    let steps = ((ratio * 32.0).ceil() as usize).max(4);
    let points: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let angle = -FRAC_PI_2 + TAU * ratio * (i as f32 / steps as f32);
            Pos2::new(center.x + radius * angle.cos(), center.y + radius * angle.sin())
        })
        .collect();
    painter.add(egui::Shape::line(points.clone(), Stroke::new(stroke_w, color)));
    if let (Some(&first), Some(&last)) = (points.first(), points.last()) {
        let cap_r = stroke_w * 0.48;
        painter.circle_filled(first, cap_r, color);
        painter.circle_filled(last, cap_r, color);
    }
}

/// Restrained muted-coral notification badge pill.
pub fn paint_badge(painter: &egui::Painter, center: Pos2, count: u8, scale: f32) {
    if count == 0 {
        return;
    }
    let label = if count > 9 {
        "9+".to_owned()
    } else {
        count.to_string()
    };
    let h = (11.0 * scale).max(10.0);
    let w = if label.len() > 1 { h * 1.38 } else { h };
    let rect = Rect::from_center_size(center, egui::vec2(w, h));
    let cr = CornerRadius::same((h * 0.5).round() as u8);
    painter.rect_filled(rect, cr, IOS_RED);
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        crate::screen_ui::fonts::modern((7.8 * scale).max(7.5)),
        Color32::WHITE,
    );
}

/// Pure vector SF-style checkmark (zero missing font glyphs).
pub fn paint_checkmark(painter: &egui::Painter, center: Pos2, r: f32, color: Color32) {
    let st = Stroke::new((r * 0.36).max(1.2), color);
    let p0 = Pos2::new(center.x - r * 0.55, center.y + r * 0.04);
    let p1 = Pos2::new(center.x - r * 0.12, center.y + r * 0.46);
    let p2 = Pos2::new(center.x + r * 0.62, center.y - r * 0.42);
    painter.line_segment([p0, p1], st);
    painter.line_segment([p1, p2], st);
}

/// Pure vector crisp `×` glyph (used in iOS circular dismiss button).
pub fn paint_close_x(painter: &egui::Painter, center: Pos2, r: f32, color: Color32) {
    let st = Stroke::new((r * 0.34).max(1.25), color);
    painter.line_segment(
        [Pos2::new(center.x - r, center.y - r), Pos2::new(center.x + r, center.y + r)],
        st,
    );
    painter.line_segment(
        [Pos2::new(center.x + r, center.y - r), Pos2::new(center.x - r, center.y + r)],
        st,
    );
}

/// Six crisp SF Symbols–inspired geometric vector icons (zero PNGs).
pub fn paint_shortcut_icon(
    painter: &egui::Painter,
    shortcut: ActivityShortcut,
    center: Pos2,
    r: f32,
    color: Color32,
) {
    let s = Stroke::new((r * 0.24).max(1.05), color);
    match shortcut {
        ActivityShortcut::Main => {
            let pts = vec![
                Pos2::new(center.x, center.y - r),
                Pos2::new(center.x + r * 0.32, center.y - r * 0.32),
                Pos2::new(center.x + r, center.y),
                Pos2::new(center.x + r * 0.32, center.y + r * 0.32),
                Pos2::new(center.x, center.y + r),
                Pos2::new(center.x - r * 0.32, center.y + r * 0.32),
                Pos2::new(center.x - r, center.y),
                Pos2::new(center.x - r * 0.32, center.y - r * 0.32),
            ];
            painter.add(egui::Shape::closed_line(pts, s));
        }
        ActivityShortcut::Daily => {
            let box_r = Rect::from_center_size(center, egui::vec2(r * 1.35, r * 1.55));
            painter.rect_stroke(box_r, CornerRadius::same(2), s, StrokeKind::Middle);
            painter.line_segment(
                [Pos2::new(center.x - r * 0.34, center.y - r * 0.22), Pos2::new(center.x + r * 0.34, center.y - r * 0.22)],
                s,
            );
            painter.line_segment(
                [Pos2::new(center.x - r * 0.34, center.y + r * 0.24), Pos2::new(center.x + r * 0.18, center.y + r * 0.24)],
                s,
            );
        }
        ActivityShortcut::Welfare => {
            let box_r = Rect::from_center_size(Pos2::new(center.x, center.y + r * 0.14), egui::vec2(r * 1.45, r * 1.18));
            painter.rect_stroke(box_r, CornerRadius::same(2), s, StrokeKind::Middle);
            painter.line_segment([Pos2::new(center.x, box_r.top() - r * 0.24), Pos2::new(center.x, box_r.bottom())], s);
            painter.line_segment([Pos2::new(box_r.left(), center.y + r * 0.06), Pos2::new(box_r.right(), center.y + r * 0.06)], s);
        }
        ActivityShortcut::Weekly => {
            let pts = vec![
                Pos2::new(center.x - r * 0.78, center.y + r * 0.58),
                Pos2::new(center.x - r * 0.78, center.y - r * 0.3),
                Pos2::new(center.x - r * 0.28, center.y + r * 0.12),
                Pos2::new(center.x, center.y - r * 0.66),
                Pos2::new(center.x + r * 0.28, center.y + r * 0.12),
                Pos2::new(center.x + r * 0.78, center.y - r * 0.3),
                Pos2::new(center.x + r * 0.78, center.y + r * 0.58),
            ];
            painter.add(egui::Shape::closed_line(pts, s));
        }
        ActivityShortcut::Dungeon => {
            painter.line_segment([Pos2::new(center.x, center.y - r * 0.86), Pos2::new(center.x - r * 0.52, center.y - r * 0.32)], s);
            painter.line_segment([Pos2::new(center.x, center.y - r * 0.86), Pos2::new(center.x + r * 0.52, center.y - r * 0.32)], s);
            for (y_off, half_w) in [(-0.32, 0.54), (0.18, 0.70), (0.68, 0.84)] {
                painter.line_segment(
                    [Pos2::new(center.x - r * half_w, center.y + r * y_off), Pos2::new(center.x + r * half_w, center.y + r * y_off)],
                    s,
                );
            }
            painter.line_segment([Pos2::new(center.x - r * 0.4, center.y - r * 0.32), Pos2::new(center.x - r * 0.54, center.y + r * 0.68)], s);
            painter.line_segment([Pos2::new(center.x + r * 0.4, center.y - r * 0.32), Pos2::new(center.x + r * 0.54, center.y + r * 0.68)], s);
        }
        ActivityShortcut::Calendar => {
            painter.circle_stroke(center, r * 0.82, s);
            painter.line_segment([center, Pos2::new(center.x, center.y - r * 0.46)], s);
            painter.line_segment([center, Pos2::new(center.x + r * 0.4, center.y + r * 0.16)], s);
        }
    }
}
