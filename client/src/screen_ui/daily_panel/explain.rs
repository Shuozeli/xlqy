//! 说明: the topic list on the left, the selected page (a one-line answer,
//! then bullet lines wrapped to the column) on the right.

use bevy_egui::egui::{self, Align2, CornerRadius, Pos2};
use xlqy_core::daily_panel::{DailyEvent, DailyPanelView};
use xlqy_testkit::UiNodeKind;

use super::{event, BOTTOM, PARENT, TOP, W, X};
use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, SourceRect};

const LIST_W: f32 = 124.0;
const TOPIC_H: f32 = 30.0;
const PAGE_X: f32 = X + LIST_W + 10.0;
const PAGE_W: f32 = W - LIST_W - 10.0;

pub(super) fn draw(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, view: &DailyPanelView) {
    let s = frame.plane.scale;
    for (index, topic) in view.topics.iter().enumerate() {
        let src = (X, TOP + index as f32 * (TOPIC_H + 4.0), LIST_W, TOPIC_H);
        let id = format!("daily-panel.topic.{}", topic.id);
        let rect = frame.rect(src.0, src.1, src.2, src.3);
        let response = frame.interact(ui, &id, rect);
        let selected = index == view.topic;
        let ink = if selected { theme::CTA_TEXT } else { theme::LABEL };
        if selected {
            ui.painter().rect_filled(rect, CornerRadius::same((7.0 * s) as u8), theme::CTA_BG);
        } else {
            fx::paint_ios_card(ui.painter(), rect, 7.0 * s, response.hovered());
        }
        glass::text(ui, frame, (src.0 + 10.0, src.1, src.2 - 14.0, src.3), (topic.title, 10.5, ink), Align2::LEFT_CENTER);
        if response.clicked() && !selected {
            frame.events.push(event(DailyEvent::SelectTopic(u8::try_from(index).unwrap_or(u8::MAX))));
        }
        let paint = vec![glass::text_trace(topic.title, "daily-panel.topic", 10.5, ink)];
        frame.record(&id, PARENT, UiNodeKind::Button, src, paint, Some("typed_ui_event"));
    }

    let Some(topic) = view.topics.get(view.topic) else {
        return;
    };
    let page = (PAGE_X, TOP, PAGE_W, BOTTOM - TOP);
    let rect = frame.rect(page.0, page.1, page.2, page.3);
    fx::paint_ios_card(ui.painter(), rect, 10.0 * s, false);
    frame.record("daily-panel.explain", PARENT, UiNodeKind::Container, page, Vec::new(), None);
    let mut y = TOP + 10.0;
    y += wrapped(ui, frame, ("daily-panel.explain.lead", (PAGE_X + 12.0, y, PAGE_W - 24.0)), topic.lead, (11.5, theme::IOS_ORANGE));
    y += 6.0;
    for (index, line) in topic.lines.iter().enumerate() {
        let dot = frame.rect(PAGE_X + 15.0, y + 7.0, 0.0, 0.0).min;
        ui.painter().circle_filled(Pos2::new(dot.x, dot.y), 1.8 * s, theme::LABEL_2);
        let id = format!("daily-panel.explain.line.{index}");
        y += wrapped(ui, frame, (&id, (PAGE_X + 24.0, y, PAGE_W - 36.0)), line, (10.0, theme::LABEL)) + 5.0;
    }
}

/// Paint `text` wrapped to `width` at `(x, y)` (source units) and trace it;
/// returns its height in source units.
fn wrapped(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    (id, (x, y, width)): (&str, (f32, f32, f32)),
    text: &str,
    (size, color): (f32, egui::Color32),
) -> f32 {
    let s = frame.plane.scale;
    let galley = ui.painter().layout(text.to_owned(), glass::font(frame, size), color, width * s);
    let height = galley.size().y / s;
    let origin = frame.rect(x, y, width, height).min;
    ui.painter().galley(origin, galley, color);
    let src: SourceRect = (x, y, width, height);
    frame.record(id, "daily-panel.explain", UiNodeKind::Text, src, vec![glass::text_trace(text, id, size, color)], None);
    height
}
