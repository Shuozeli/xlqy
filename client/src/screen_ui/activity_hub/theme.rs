//! Classical Xianxia "Obsidian-Jade & Burnished Gold" (墨玉描金) UI palette:
//! deep translucent jade-obsidian surfaces, gilded gold borders & top catchlights,
//! burnished imperial-gold primary CTAs, and warm parchment typography — zero blur,
//! zero external PNGs, consistent across ActivityHub, Gacha Wheel, and V3 sheets.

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

// Obsidian-Jade translucent 3-tier surface hierarchy (墨玉沉底)
pub const SHEET_BG: Color32 = rgba(11, 22, 26, 240);
pub const HUD_GLASS: Color32 = rgba(13, 26, 31, 226);
pub const HUD_GLASS_HOVER: Color32 = rgba(24, 46, 53, 236);
pub const HUD_GLASS_ACTIVE: Color32 = rgba(36, 66, 74, 244);
pub const CARD_BG: Color32 = rgba(17, 34, 40, 232);
pub const CARD_HOVER: Color32 = rgba(25, 48, 56, 240);
pub const WELL_BG: Color32 = rgba(8, 17, 21, 224);
pub const THUMB_BG: Color32 = rgba(68, 52, 24, 236);
pub const PILL_NEUTRAL: Color32 = rgba(21, 41, 47, 232);
pub const ISLAND_BG: Color32 = rgba(9, 18, 22, 246);

// Burnished Imperial Gold Primary CTA (描金主按钮)
pub const CTA_BG: Color32 = Color32::from_rgb(234, 186, 86);
pub const CTA_BG_TOP: Color32 = Color32::from_rgb(248, 214, 126);
pub const CTA_BG_BOT: Color32 = Color32::from_rgb(208, 150, 52);
pub const CTA_TEXT: Color32 = Color32::from_rgb(35, 22, 4);
pub const GOLD_TITLE: Color32 = Color32::from_rgb(246, 213, 138);
pub const GOLD_BRIGHT: Color32 = Color32::from_rgb(255, 230, 150);

// Gilded Optical Rims & Specular Catchlights (描金细边)
pub const GLASS_EDGE: Color32 = rgba(214, 176, 98, 132);
pub const GLASS_SPECULAR: Color32 = rgba(248, 222, 150, 124);
pub const CARD_EDGE: Color32 = rgba(212, 174, 96, 54);
pub const CARD_SPECULAR: Color32 = rgba(245, 216, 144, 66);
pub const SEPARATOR: Color32 = rgba(212, 174, 96, 40);

// Xianxia Semantic Accents (matching Scheme A 万兽仙坛 prototype)
pub const IOS_BLUE: Color32 = Color32::from_rgb(106, 198, 222);
pub const IOS_BLUE_SOFT: Color32 = rgba(88, 182, 210, 40);

pub const IOS_GREEN: Color32 = Color32::from_rgb(92, 208, 154);
pub const IOS_GREEN_SOFT: Color32 = rgba(52, 184, 130, 40);
pub const IOS_GREEN_RING: Color32 = rgba(92, 208, 154, 126);

pub const IOS_ORANGE: Color32 = Color32::from_rgb(246, 204, 102);
pub const IOS_ORANGE_SOFT: Color32 = rgba(245, 196, 84, 44);

pub const IOS_RED: Color32 = Color32::from_rgb(224, 108, 100);
pub const IOS_RED_SOFT: Color32 = rgba(216, 90, 84, 42);

pub const IOS_PURPLE: Color32 = Color32::from_rgb(198, 144, 248);
pub const IOS_PURPLE_SOFT: Color32 = rgba(168, 108, 234, 44);

pub const IOS_TEAL: Color32 = Color32::from_rgb(104, 206, 196);
pub const IOS_TEAL_SOFT: Color32 = rgba(88, 190, 182, 38);

pub const IOS_INDIGO: Color32 = Color32::from_rgb(36, 72, 82);

// Warm Parchment / Jade Typography Hierarchy
pub const LABEL: Color32 = Color32::from_rgb(243, 234, 214);
pub const LABEL_2: Color32 = Color32::from_rgb(156, 181, 176);
pub const LABEL_3: Color32 = Color32::from_rgb(104, 128, 126);

/// Xianxia Jade-Gold Activity Ring with smooth rounded endcaps starting at 12 o'clock.
pub fn paint_activity_ring(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    ratio: f32,
    stroke_w: f32,
    color: Color32,
) {
    let track = rgba(212, 174, 96, 36);
    painter.circle_stroke(center, radius, Stroke::new(stroke_w, track));
    painter.circle_stroke(
        center,
        radius + stroke_w * 0.55,
        Stroke::new(0.8, rgba(245, 216, 144, 34)),
    );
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
