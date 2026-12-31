//! 教程: the small 「?」 in the head of a window. It opens the page of the
//! website's guide about what the window shows (`xlqy_core::guide_links`).
//! It takes free place only; nothing else in a head moves for it.

use bevy_egui::egui::{self, Align2, Color32, Stroke};
use xlqy_core::guide_links::GuideTopic;
use xlqy_core::UiEvent;
use xlqy_testkit::UiNodeKind;

use super::activity_hub::theme;
use super::frame::ScreenFrame;
use super::glass::{self, SourceRect};

/// Width and height of the 「?」.
pub(crate) const SIZE: f32 = 14.0;

/// The 「?」 with its left top corner at `place`.
pub(crate) fn draw(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, parent: &str, topic: GuideTopic, place: (f32, f32)) {
    let id = format!("{parent}.guide");
    let src = (place.0, place.1, SIZE, SIZE);
    let rect = frame.rect(src.0, src.1, src.2, src.3);
    let response = frame.interact(ui, &id, rect);
    let (fill, ink) = if response.hovered() {
        (theme::rgba(214, 176, 98, 66), Color32::WHITE)
    } else {
        (theme::PILL_NEUTRAL, theme::GOLD_TITLE)
    };
    let radius = rect.width() * 0.5 - 0.5;
    ui.painter().circle(rect.center(), radius, fill, Stroke::new(0.85, theme::GLASS_EDGE));
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, "?", glass::font(frame, 9.6), ink);
    frame.record(
        &id,
        parent,
        UiNodeKind::Button,
        src,
        vec![glass::text_trace("?", "guide", 9.6, ink)],
        Some("typed_ui_event"),
    );
    if response.clicked() {
        frame.events.push(UiEvent::OpenGuide(topic));
    }
    response.on_hover_text(xlqy_core::tr!("教程：{}", topic.title()));
}

/// Behind a title which was drawn left-aligned in `src`.
pub(crate) fn after_title(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    parent: &str,
    topic: GuideTopic,
    src: SourceRect,
    (title, size): (&str, f32),
) {
    let font = glass::font(frame, size);
    let drawn = ui.painter().layout_no_wrap(title.to_owned(), font, Color32::WHITE).size().x;
    let width = (drawn / frame.plane.scale).min(src.2 - SIZE - 5.0);
    draw(ui, frame, parent, topic, (src.0 + width + 5.0, src.1 + (src.3 - SIZE) * 0.5));
}

/// In the head of a window with the original's art: on the plain part of the
/// bar, left of the cloud ornament that ends at the ×.
pub(crate) fn beside_close(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, parent: &str, topic: GuideTopic, close: SourceRect) {
    let y = close.1 + (close.3 - SIZE) * 0.5;
    draw(ui, frame, parent, topic, (close.0 - 78.0, y));
}
