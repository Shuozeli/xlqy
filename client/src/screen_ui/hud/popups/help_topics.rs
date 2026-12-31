//! The right pane of 帮助: every tutorial of the website's guide.

use bevy_egui::egui;
use xlqy_core::guide_links::GuideTopic;
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

use super::HudFrame;
use crate::ui;

/// The dark pane of the panel's art.
const PANE: (f32, f32, f32, f32) = (300.0, 208.0, 320.0, 150.0);
const COLUMNS: usize = 4;
const CAPTION: f32 = 14.0;
const ROW: f32 = 13.5;

fn cell(index: usize) -> (f32, f32, f32, f32) {
    let width = PANE.2 / COLUMNS as f32;
    let (column, row) = ((index % COLUMNS) as f32, (index / COLUMNS) as f32);
    (PANE.0 + column * width, PANE.1 + CAPTION + row * ROW, width, ROW)
}

pub(super) fn draw(ui: &mut egui::Ui, frame: &mut HudFrame<'_>) {
    let caption = xlqy_core::tr!("教程：点一下，用浏览器打开");
    let src = (PANE.0, PANE.1, PANE.2, CAPTION);
    label(ui, frame, src, caption, egui::Color32::from_rgb(190, 190, 190));
    frame.record("hud.help.guide", "hud.help", UiNodeKind::Text, src, vec![text(caption)], None);
    for (index, topic) in GuideTopic::ALL.into_iter().enumerate() {
        let src = cell(index);
        let id = format!("hud.help.guide.{}", topic.id());
        let response = frame.interact(ui, &id, frame.rect(src.0, src.1, src.2, src.3));
        let color = if response.hovered() {
            egui::Color32::YELLOW
        } else {
            egui::Color32::from_rgb(250, 250, 10)
        };
        label(ui, frame, src, topic.title(), color);
        frame.record(&id, "hud.help", UiNodeKind::Button, src, vec![text(topic.title())], Some("typed_ui_event"));
        if response.clicked() {
            frame.events.push(ui::UiEvent::OpenGuide(topic));
        }
    }
}

fn label(ui: &egui::Ui, frame: &HudFrame<'_>, src: (f32, f32, f32, f32), value: &str, color: egui::Color32) {
    let rect = frame.rect(src.0, src.1, src.2, src.3);
    let font = crate::screen_ui::fonts::source(frame.plane.scale);
    ui.painter().text(rect.left_center(), egui::Align2::LEFT_CENTER, value, font, color);
}

fn text(value: &str) -> UiPaintTrace {
    UiPaintTrace::Text {
        value: value.into(),
        role: "help-row".into(),
        font_size_centi: 1200,
        color: "source.help.row".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_topic_has_a_place_of_its_own_in_the_pane() {
        // Act
        let last = cell(GuideTopic::ALL.len() - 1);

        // Assert
        assert!(last.1 + last.3 <= PANE.1 + PANE.3, "{last:?}");
    }
}
