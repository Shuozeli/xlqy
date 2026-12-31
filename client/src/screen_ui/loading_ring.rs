//! The waiting notice of a window: a small turning ring in gold and jade with
//! the text beside it, drawn in code. Any window may use it for a request
//! that waits for the server (`xlqy_app::Waiting` says when). The phone draws
//! the same ring in `LoadingRing.gd`.
//!
//! The ring turns by the clock, not by the frame, and asks for another frame
//! only while it is on screen.

use std::f32::consts::TAU;
use std::time::Duration;

use bevy_egui::egui::{self, Color32, Pos2, Rect, Stroke};

use super::activity_hub::theme;

/// One turn of the ring.
const TURN_SECONDS: f64 = 1.1;
/// The bright part of the ring.
const SWEEP: f32 = TAU * 0.32;
const SEGMENTS: usize = 14;
const TRACK: Color32 = theme::rgba(214, 176, 98, 70);
/// Light enough to read the page through it.
const VEIL: Color32 = theme::rgba(6, 13, 16, 132);
/// Redraw pace while something waits.
const FRAME: Duration = Duration::from_millis(33);

/// Where the ring's head stands at `seconds`, clockwise from the right.
fn head_angle(seconds: f64) -> f32 {
    (seconds / TURN_SECONDS).rem_euclid(1.0) as f32 * TAU
}

fn paint_ring(ui: &egui::Ui, center: Pos2, radius: f32) {
    let painter = ui.painter();
    let width = (radius * 0.3).max(1.2);
    painter.circle_stroke(center, radius, Stroke::new(width, TRACK));
    let head = head_angle(ui.input(|input| input.time));
    let at = |part: f32| center + egui::Vec2::angled(head - SWEEP * (1.0 - part)) * radius;
    for index in 0..SEGMENTS {
        let part = index as f32 / SEGMENTS as f32;
        // Jade at the tail, gold at the head.
        let color = theme::IOS_GREEN
            .lerp_to_gamma(theme::GOLD_BRIGHT, part)
            .gamma_multiply(0.25 + 0.75 * part);
        let next = (index + 1) as f32 / SEGMENTS as f32;
        painter.line_segment([at(part), at(next)], Stroke::new(width, color));
    }
    painter.circle_filled(at(1.0), width * 0.5, theme::GOLD_BRIGHT);
    ui.ctx().request_repaint_after(FRAME);
}

/// The ring with `text` beside it inside `rect`, one line, at `align`.
/// `size` is the text size in points.
pub(crate) fn notice(ui: &egui::Ui, rect: Rect, align: egui::Align, text: &str, size: f32) {
    let radius = size * 0.42;
    let gap = size * 0.4;
    let font = super::fonts::modern(size.max(9.0));
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, theme::LABEL);
    let lead = radius * 2.0 + gap;
    let area = egui::vec2(lead + galley.size().x, galley.size().y);
    let left = align.align_size_within_range(area.x, rect.x_range()).min;
    let middle = rect.center().y;
    paint_ring(ui, egui::pos2(left + radius, middle), radius);
    ui.painter()
        .galley(egui::pos2(left + lead, middle - area.y / 2.0), galley, theme::LABEL);
}

/// A light veil over `rect` with the ring in its middle. It only paints: what
/// the window lets through under it is the window's own choice.
pub(crate) fn veil(ui: &egui::Ui, rect: Rect, rounding: f32, text: &str, size: f32) {
    ui.painter().rect_filled(rect, rounding, VEIL);
    let plate = Rect::from_center_size(rect.center(), egui::vec2(size * 13.0, size * 3.0));
    ui.painter().rect_filled(plate, size * 0.8, theme::ISLAND_BG);
    ui.painter().rect_stroke(
        plate,
        size * 0.8,
        Stroke::new(1.0, theme::GLASS_EDGE),
        egui::StrokeKind::Inside,
    );
    notice(ui, plate, egui::Align::Center, text, size);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ring_turns_by_the_clock() {
        // Arrange
        let times = [0.0, TURN_SECONDS / 4.0, TURN_SECONDS * 1_000_000.25];

        // Act
        let angles = times.map(head_angle);

        // Assert: also after days of play.
        assert_eq!(angles[0], 0.0);
        assert!((angles[1] - TAU / 4.0).abs() < 1e-4);
        assert!((angles[2] - TAU / 4.0).abs() < 1e-3);
    }

    #[test]
    fn a_window_repaints_for_the_ring_only_while_it_is_shown() {
        // Arrange
        let context = egui::Context::default();
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(200.0, 30.0));
        let pause = |shown: bool| {
            let mut output = egui::FullOutput::default();
            for _ in 0..4 {
                output = context.run_ui(Default::default(), |ui| {
                    if shown {
                        notice(ui, rect, egui::Align::Center, "…", 12.0);
                    }
                });
            }
            output.viewport_output[&egui::ViewportId::ROOT].repaint_delay
        };

        // Act
        let pauses = [pause(true), pause(false)];

        // Assert
        assert!(pauses[0] <= FRAME, "{pauses:?}");
        assert!(pauses[1] > Duration::from_secs(3_600), "{pauses:?}");
    }
}
