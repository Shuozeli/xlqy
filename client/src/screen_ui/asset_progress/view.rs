//! Paints the loading panel on a tooltip-order layer painter: nothing here
//! creates a widget or an area, so egui never reports the pointer over it.
//!
//! Layout inside the band: a spinner and the headline with a large percent,
//! a thick track with a moving shine, then the file/MB detail on the left and
//! the hint on the right. The gold border breathes so the panel catches the
//! eye without flashing.

use std::f32::consts::TAU;

use bevy_egui::egui;

use super::model::{LoadingBar, BAND, TRACK_HEIGHT};
use crate::screen_ui::root::SourcePlane;

const BACKDROP: egui::Color32 = egui::Color32::from_rgba_premultiplied(12, 9, 5, 225);
const BORDER: (u8, u8, u8) = (222, 184, 92);
const TRACK: egui::Color32 = egui::Color32::from_rgb(58, 46, 30);
const FILL: egui::Color32 = egui::Color32::from_rgb(222, 184, 92);
const SHINE: egui::Color32 = egui::Color32::from_rgba_premultiplied(120, 110, 80, 120);
const TITLE: egui::Color32 = egui::Color32::from_rgb(255, 232, 160);
const TEXT: egui::Color32 = egui::Color32::from_rgb(240, 226, 190);
const MUTED: egui::Color32 = egui::Color32::from_rgb(190, 176, 140);
const ALERT: egui::Color32 = egui::Color32::from_rgb(255, 120, 96);
const TITLE_POINTS: f32 = 14.0;
const PERCENT_POINTS: f32 = 16.0;
const SMALL_POINTS: f32 = 10.5;

pub fn draw(context: &egui::Context, plane: SourcePlane, bar: &LoadingBar) {
    let s = plane.scale;
    let time = context.input(|input| input.time) as f32;
    let (x, y, width, height) = BAND;
    let band = plane.rect(x, y, width, height);
    let layer = egui::LayerId::new(
        egui::Order::Tooltip,
        egui::Id::new("xlqy.screen.asset_progress"),
    );
    let painter = context.layer_painter(layer);

    // Backdrop and a slowly breathing border (1.4 s period).
    let breath = 0.6 + 0.4 * (time * TAU / 1.4).sin().abs();
    let border = egui::Color32::from_rgba_unmultiplied(
        BORDER.0,
        BORDER.1,
        BORDER.2,
        (255.0 * breath) as u8,
    );
    painter.rect_filled(band, 4.0 * s, BACKDROP);
    painter.rect_stroke(
        band,
        4.0 * s,
        egui::Stroke::new(1.5 * s, border),
        egui::StrokeKind::Inside,
    );

    let pad = 8.0 * s;
    let left = band.min.x + pad;
    let right = band.max.x - pad;
    let title_center_y = band.min.y + 11.0 * s;

    // Spinner: eight dots, the brightest one walking around.
    let spinner_center = egui::pos2(left + 6.0 * s, title_center_y);
    let head = (time * 10.0) as usize % 8;
    for dot in 0..8 {
        let angle = dot as f32 / 8.0 * TAU;
        let age = (head + 8 - dot) % 8;
        let alpha = (255 - age as u32 * 28).max(40) as u8;
        painter.circle_filled(
            spinner_center + egui::vec2(angle.cos(), angle.sin()) * 5.0 * s,
            1.3 * s,
            egui::Color32::from_rgba_unmultiplied(BORDER.0, BORDER.1, BORDER.2, alpha),
        );
    }
    painter.text(
        egui::pos2(left + 16.0 * s, title_center_y),
        egui::Align2::LEFT_CENTER,
        &bar.title,
        egui::FontId::proportional(TITLE_POINTS * s),
        TITLE,
    );
    painter.text(
        egui::pos2(right, title_center_y),
        egui::Align2::RIGHT_CENTER,
        &bar.percent,
        egui::FontId::proportional(PERCENT_POINTS * s),
        TITLE,
    );

    // Track, fill and a shine that sweeps across the filled part.
    let track = egui::Rect::from_min_size(
        egui::pos2(left, band.min.y + 23.0 * s),
        egui::vec2(right - left, TRACK_HEIGHT * s),
    );
    let radius = TRACK_HEIGHT * s / 2.0;
    painter.rect_filled(track, radius, TRACK);
    let filled = egui::Rect::from_min_size(
        track.min,
        egui::vec2(track.width() * bar.fraction, track.height()),
    );
    if filled.width() > 0.0 {
        painter.rect_filled(filled, radius, FILL);
        let sweep = (time * 0.8).fract();
        let shine_width = 36.0 * s;
        let shine_x = filled.min.x - shine_width + (filled.width() + shine_width) * sweep;
        let shine = egui::Rect::from_min_size(
            egui::pos2(shine_x, filled.min.y),
            egui::vec2(shine_width, filled.height()),
        )
        .intersect(filled);
        if shine.width() > 0.0 {
            painter.rect_filled(shine, radius, SHINE);
        }
    }

    // Detail on the left, hint (or the failure count) on the right.
    let small = egui::FontId::proportional(SMALL_POINTS * s);
    let line_y = band.max.y - 9.0 * s;
    painter.text(
        egui::pos2(left, line_y),
        egui::Align2::LEFT_CENTER,
        &bar.detail,
        small.clone(),
        TEXT,
    );
    painter.text(
        egui::pos2(right, line_y),
        egui::Align2::RIGHT_CENTER,
        &bar.hint,
        small,
        if bar.has_failures { ALERT } else { MUTED },
    );

    // Keep the spinner, border and shine moving while the panel is up.
    context.request_repaint();
}
