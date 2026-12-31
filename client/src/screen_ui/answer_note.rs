//! 「正在处理…」 at the place of the click, for the windows of the game: the
//! server has not answered the last click yet. One small plate on top of
//! everything, so that every window has it and none has to make room for it.
//! It takes no click; the window under it keeps working.

use bevy_egui::egui::{self, Pos2, Rect, Stroke};
use xlqy_app::WaitNote;
use xlqy_testkit::{UiNodeKind, UiRenderTree};

use super::activity_hub::theme;
use super::{frame::ScreenFrame, loading_ring, root::SourcePlane};

const ID: &str = "screen.answer-note";
/// In source pixels.
const TEXT: f32 = 11.0;
const HEIGHT: f32 = 22.0;
/// Free place between the pointer and the plate.
const AWAY: f32 = 16.0;

/// Where the plate for a click at `click` goes: above it, below it where the
/// screen ends, and always inside `screen`.
fn plate(screen: Rect, click: Pos2, size: egui::Vec2, away: f32) -> Rect {
    let above = click.y - away - size.y;
    let top = if above >= screen.min.y { above } else { click.y + away };
    let place = egui::pos2(click.x - size.x * 0.5, top);
    let last = (screen.max - size).max(screen.min);
    Rect::from_min_size(place.clamp(screen.min, last), size)
}

pub(super) fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    note: Option<WaitNote>,
    trace: &mut UiRenderTree,
) {
    let id = egui::Id::new(ID);
    let Some(note) = note else {
        context.data_mut(|data| data.remove::<Pos2>(id));
        return;
    };
    // It stays where it came up, also while the pointer moves on.
    let pointer = context.input(|input| input.pointer.latest_pos());
    let click = context
        .data_mut(|data| *data.get_temp_mut_or_insert_with(id, || pointer.unwrap_or(plane.rect.center())));
    let size = TEXT * plane.scale;
    let font = super::fonts::modern(size.max(9.0));
    let words = context.fonts_mut(|fonts| {
        fonts.layout_no_wrap(note.text.to_owned(), font, theme::LABEL).size().x
    });
    let area = egui::vec2(words + size * 3.2, HEIGHT * plane.scale);
    let rect = plate(plane.rect, click, area, AWAY * plane.scale);
    let source = |at: f32, from: f32| (at - from) / plane.scale;
    let (mut interactive, mut events) = (Vec::new(), Vec::new());
    ScreenFrame::new(plane, &mut interactive, &mut events, trace).record(
        ID,
        "ui.screen-tree",
        UiNodeKind::Text,
        (
            source(rect.min.x, plane.origin.x),
            source(rect.min.y, plane.origin.y),
            rect.width() / plane.scale,
            rect.height() / plane.scale,
        ),
        vec![super::glass::text_trace(note.text, "waiting", TEXT, theme::LABEL)],
        None,
    );
    egui::Area::new(id)
        .order(egui::Order::Tooltip)
        .fixed_pos(rect.min)
        .interactable(false)
        .show(context, |ui| {
            let round = rect.height() * 0.5;
            ui.painter().rect_filled(rect, round, theme::ISLAND_BG);
            ui.painter().rect_stroke(
                rect,
                round,
                Stroke::new(1.0, theme::GLASS_EDGE),
                egui::StrokeKind::Inside,
            );
            loading_ring::notice(ui, rect, egui::Align::Center, note.text, size);
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect { min: Pos2::ZERO, max: Pos2::new(800.0, 600.0) };

    #[test]
    fn the_plate_never_covers_the_click_and_stays_on_the_screen() {
        // Arrange
        let size = egui::vec2(120.0, 22.0);
        let clicks = [(400.0, 300.0), (0.0, 0.0), (800.0, 600.0), (795.0, 5.0)];

        for (x, y) in clicks {
            // Act
            let rect = plate(SCREEN, egui::pos2(x, y), size, AWAY);

            // Assert
            assert!(SCREEN.contains_rect(rect), "{x},{y}: {rect:?}");
            assert!(!rect.contains(egui::pos2(x, y)), "{x},{y}: {rect:?}");
        }
    }

    #[test]
    fn it_stays_where_it_came_up_until_the_answer() {
        // Arrange
        let context = egui::Context::default();
        let plane = SourcePlane::from_viewport(SCREEN);
        let note = WaitNote {
            stage: xlqy_app::WaitStage::Answering,
            doing: "正在领取…",
            text: "正在领取…",
        };
        let mut frame = |pointer: Pos2, note: Option<WaitNote>| {
            let mut trace = UiRenderTree::default();
            let input = egui::RawInput {
                screen_rect: Some(SCREEN),
                events: vec![egui::Event::PointerMoved(pointer)],
                ..Default::default()
            };
            let _ = context.run_ui(input, |ui| draw(ui.ctx(), plane, note, &mut trace));
            trace.nodes.iter().find(|node| node.id == ID).map(|node| format!("{:?}", node.rect))
        };

        // Act
        let first = frame(egui::pos2(300.0, 300.0), Some(note));
        let moved = frame(egui::pos2(600.0, 100.0), Some(note));
        let answered = frame(egui::pos2(600.0, 100.0), None);
        let next = frame(egui::pos2(600.0, 100.0), Some(note));

        // Assert
        assert!(first.is_some());
        assert_eq!(moved, first);
        assert_eq!(answered, None);
        assert_ne!(next, first);
    }
}
