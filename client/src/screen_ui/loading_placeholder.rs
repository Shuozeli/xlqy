//! Non-blocking visual placeholders for UI images that are still streaming in
//! (`"Loading"`) or unavailable (`"Failed"`).
//!
//! Instead of leaving panels, buttons, or backgrounds invisible/black while
//! web assets download (or when an asset is missing), every UI surface paints
//! a lightweight source-themed fallback frame immediately and replaces it the
//! instant the real texture is ready.

use bevy_egui::egui;

const LOADING_BG: egui::Color32 = egui::Color32::from_rgba_premultiplied(21, 18, 13, 225);
const MISSING_BG: egui::Color32 = egui::Color32::from_rgba_premultiplied(24, 20, 16, 220);
const BORDER: egui::Color32 = egui::Color32::from_rgba_premultiplied(100, 80, 47, 200);
const SHIMMER: egui::Color32 = egui::Color32::from_rgba_premultiplied(192, 159, 79, 220);

/// Visual mode selected for a UI image rectangle based on its texture state.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlaceholderKind {
    /// Real texture is ready; draw nothing.
    None,
    /// Texture is still downloading/decoding; show themed backdrop (plus a
    /// gentle animated label on large panels/backgrounds).
    Loading { show_label: bool },
    /// Texture is missing/failed; show a clean static fallback surface.
    Missing,
}

/// Decide which placeholder (if any) to draw for `rect` and texture `state`.
pub fn classify(rect: egui::Rect, state: &str) -> PlaceholderKind {
    match state {
        "Loaded" => PlaceholderKind::None,
        "Loading" => PlaceholderKind::Loading {
            show_label: rect.width() >= 160.0 && rect.height() >= 100.0,
        },
        _ => PlaceholderKind::Missing,
    }
}

/// Animated dot suffix (`"."`, `".."`, `"..."`) advancing smoothly at ~3 Hz.
pub fn loading_label(time_seconds: f64) -> String {
    let phase = ((time_seconds.max(0.0) * 3.0) as usize) % 3;
    let dots = match phase {
        0 => ".",
        1 => "..",
        _ => "...",
    };
    format!("{}{dots}", xlqy_core::tr!("资源加载中"))
}

/// Paint a non-blocking themed placeholder when `state != "Loaded"`.
pub fn paint_if_unavailable(ui: &egui::Ui, rect: egui::Rect, state: &str) {
    match classify(rect, state) {
        PlaceholderKind::None => {}
        PlaceholderKind::Loading { show_label } => {
            let painter = ui.painter();
            painter.rect_filled(rect, 2.0, LOADING_BG);
            painter.rect_stroke(
                rect,
                2.0,
                egui::Stroke::new(1.0, BORDER),
                egui::StrokeKind::Inside,
            );
            if show_label {
                let now = ui.ctx().input(|input| input.time);
                let label = loading_label(now);
                let pill = egui::Rect::from_center_size(
                    rect.center(),
                    egui::vec2(124.0_f32.min(rect.width() - 12.0), 22.0),
                );
                painter.rect_filled(
                    pill,
                    3.0,
                    egui::Color32::from_rgba_unmultiplied(14, 11, 8, 190),
                );
                painter.rect_stroke(
                    pill,
                    3.0,
                    egui::Stroke::new(1.0, BORDER),
                    egui::StrokeKind::Inside,
                );
                painter.text(
                    pill.center(),
                    egui::Align2::CENTER_CENTER,
                    label,
                    egui::FontId::proportional(12.0),
                    SHIMMER,
                );
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(200));
            }
        }
        PlaceholderKind::Missing => {
            let painter = ui.painter();
            painter.rect_filled(rect, 2.0, MISSING_BG);
            painter.rect_stroke(
                rect,
                2.0,
                egui::Stroke::new(1.0, BORDER),
                egui::StrokeKind::Inside,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholder_classifies_loaded_loading_and_missing_states() {
        let large = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(300.0, 200.0));
        let small = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(36.0, 36.0));

        assert_eq!(classify(large, "Loaded"), PlaceholderKind::None);
        assert_eq!(
            classify(large, "Loading"),
            PlaceholderKind::Loading { show_label: true }
        );
        assert_eq!(
            classify(small, "Loading"),
            PlaceholderKind::Loading { show_label: false }
        );
        assert_eq!(classify(large, "Failed"), PlaceholderKind::Missing);
    }

    #[test]
    fn loading_label_cycles_smoothly_across_three_dot_phases() {
        let a = loading_label(0.0);
        let b = loading_label(0.4);
        let c = loading_label(0.7);
        assert!(a.ends_with('.') && !a.ends_with(".."));
        assert!(b.ends_with("..") && !b.ends_with("..."));
        assert!(c.ends_with("..."));
    }

    #[test]
    fn egui_paint_shows_animated_placeholder_while_loading_and_static_fallback_when_failed() {
        let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 300.0));
        let input = || egui::RawInput {
            screen_rect: Some(rect),
            ..Default::default()
        };

        // 1. Loading large panel paints shapes AND keeps requesting a timed repaint on steady frames.
        let loading_ctx = egui::Context::default();
        let mut loading_output = loading_ctx.run_ui(input(), |ui| {
            paint_if_unavailable(ui, rect, "Loading");
        });
        for _ in 0..2 {
            loading_output = loading_ctx.run_ui(input(), |ui| {
                paint_if_unavailable(ui, rect, "Loading");
            });
        }
        assert!(!loading_output.shapes.is_empty());
        let repaint = loading_output
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .expect("root viewport")
            .repaint_delay;
        assert!(repaint <= std::time::Duration::from_millis(250));

        // 2. Failed (missing asset) paints a static fallback without scheduling steady-state repaints.
        let failed_ctx = egui::Context::default();
        let mut failed_output = failed_ctx.run_ui(input(), |ui| {
            paint_if_unavailable(ui, rect, "Failed");
        });
        for _ in 0..2 {
            failed_output = failed_ctx.run_ui(input(), |ui| {
                paint_if_unavailable(ui, rect, "Failed");
            });
        }
        assert!(!failed_output.shapes.is_empty());
        let failed_repaint = failed_output
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .expect("root viewport")
            .repaint_delay;
        assert!(failed_repaint > std::time::Duration::from_secs(1));

        // 3. Loaded paints no placeholder shapes at all.
        let loaded_ctx = egui::Context::default();
        let loaded_output = loaded_ctx.run_ui(input(), |ui| {
            paint_if_unavailable(ui, rect, "Loaded");
        });
        assert!(loaded_output.shapes.is_empty());
    }
}
