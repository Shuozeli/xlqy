use bevy_egui::egui;
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

use super::HudFrame;

const BACKGROUND: egui::Color32 = egui::Color32::from_rgb(8, 18, 20);
const BORDER: egui::Color32 = egui::Color32::from_rgb(198, 162, 92);
const TEXT: egui::Color32 = egui::Color32::from_rgb(255, 244, 204);

pub fn show(
    ui: &egui::Ui,
    frame: &mut HudFrame<'_>,
    id: &str,
    parent: &str,
    hint: &str,
    response: &egui::Response,
    above: bool,
) {
    if !response.hovered() || hint.is_empty() {
        return;
    }
    let source_button = frame.plane.source_rect(response.rect);
    let width = (hint.chars().count() as f32 * 10.0 + 10.0).clamp(42.0, 180.0);
    let x = source_button.0.clamp(2.0, 798.0 - width);
    let y = if above {
        (source_button.1 - 18.0).max(2.0)
    } else {
        (source_button.1 + source_button.3 + 2.0).min(582.0)
    };
    let rect = frame.rect(x, y, width, 16.0);
    egui::Area::new(format!("xlqy.source-tooltip.{id}").into())
        .order(egui::Order::Tooltip)
        .interactable(false)
        // The first sizing pass otherwise registers egui's large default Area
        // rectangle. Even a hover-only Area can occlude the button below it
        // for the next hit-test, swallowing a press immediately after hover.
        .default_size(rect.size())
        .fixed_pos(rect.min)
        .show(ui.ctx(), |tooltip_ui| {
            tooltip_ui.set_min_size(rect.size());
            tooltip_ui.set_max_size(rect.size());
            // Area painters use viewport coordinates. Painting at Pos2::ZERO
            // put every tooltip in the top-left corner even though its Area
            // had the correct source-relative position.
            let local = egui::Rect::from_min_size(tooltip_ui.min_rect().min, rect.size());
            tooltip_ui.painter().rect_filled(local, 0.0, BACKGROUND);
            tooltip_ui
                .painter()
                .rect_stroke(local, 0.0, (1.0, BORDER), egui::StrokeKind::Inside);
            tooltip_ui.painter().text(
                local.center(),
                egui::Align2::CENTER_CENTER,
                hint,
                crate::screen_ui::fonts::source(frame.plane.scale),
                TEXT,
            );
        });
    frame.record(
        format!("{id}.tooltip"),
        parent,
        UiNodeKind::Text,
        (x, y, width, 16.0),
        vec![UiPaintTrace::Text {
            value: hint.into(),
            role: "source-tooltip".into(),
            font_size_centi: 1200,
            color: "source-tooltip".into(),
        }],
        None,
    );
}

/// Anchors the hover tooltip to the LEFT of `response` so right-edge HUD
/// capsules (`活动/打宝/工坊/仙坛`) never overlap the adjacent minimap.
pub fn show_left(
    ui: &egui::Ui,
    frame: &mut HudFrame<'_>,
    id: &str,
    parent: &str,
    hint: &str,
    response: &egui::Response,
) {
    if !response.hovered() || hint.is_empty() {
        return;
    }
    let source_button = frame.plane.source_rect(response.rect);
    let width = (hint.chars().count() as f32 * 10.0 + 14.0).clamp(48.0, 220.0);
    let x = (source_button.0 - width - 6.0).max(2.0);
    let y = (source_button.1 + (source_button.3 - 16.0) * 0.5).clamp(2.0, 582.0);
    let rect = frame.rect(x, y, width, 16.0);
    egui::Area::new(format!("xlqy.source-tooltip.{id}").into())
        .order(egui::Order::Tooltip)
        .interactable(false)
        .default_size(rect.size())
        .fixed_pos(rect.min)
        .show(ui.ctx(), |tooltip_ui| {
            tooltip_ui.set_min_size(rect.size());
            tooltip_ui.set_max_size(rect.size());
            let local = egui::Rect::from_min_size(tooltip_ui.min_rect().min, rect.size());
            tooltip_ui.painter().rect_filled(local, 3.0, BACKGROUND);
            tooltip_ui
                .painter()
                .rect_stroke(local, 3.0, (1.0, BORDER), egui::StrokeKind::Inside);
            tooltip_ui.painter().text(
                local.center(),
                egui::Align2::CENTER_CENTER,
                hint,
                crate::screen_ui::fonts::source(frame.plane.scale),
                TEXT,
            );
        });
    frame.record(
        format!("{id}.tooltip"),
        parent,
        UiNodeKind::Text,
        (x, y, width, 16.0),
        vec![UiPaintTrace::Text {
            value: hint.into(),
            role: "source-tooltip".into(),
            font_size_centi: 1200,
            color: "source-tooltip".into(),
        }],
        None,
    );
}

#[cfg(test)]
mod tests {
    #[test]
    fn tooltip_width_uses_source_text_length_with_bounds() {
        // Arrange
        let short = "状态[A]";
        let long = "这是一个非常非常非常非常非常非常非常长的原版提示";

        // Act
        let short_width = (short.chars().count() as f32 * 10.0 + 10.0).clamp(42.0, 180.0);
        let long_width = (long.chars().count() as f32 * 10.0 + 10.0).clamp(42.0, 180.0);

        // Assert
        assert_eq!(short_width, 60.0);
        assert_eq!(long_width, 180.0);
    }
}
