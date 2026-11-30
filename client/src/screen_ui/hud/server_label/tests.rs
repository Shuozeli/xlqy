use bevy_egui::egui;
use xlqy_testkit::{UiPaintTrace, UiRenderTree};

use super::*;
use crate::screen_ui::root::SourcePlane;

const CLOCK: LocalClock = LocalClock {
    month: 3,
    day: 7,
    hour: 9,
    minute: 5,
};

/// Run one egui frame of the label; `click` presses and releases on it.
fn frame_text(context: &egui::Context, click: bool, ping_ms: Option<u32>) -> String {
    let plane = SourcePlane::from_viewport(egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(800.0, 600.0),
    ));
    let point = egui::pos2(40.0, 9.0);
    let mut input = egui::RawInput::default();
    input.events.push(egui::Event::PointerMoved(point));
    if click {
        for pressed in [true, false] {
            input.events.push(egui::Event::PointerButton {
                pos: point,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            });
        }
    }
    let mut trace = UiRenderTree::default();
    let (mut rects, mut events) = (Vec::new(), Vec::new());
    let _ = context.run_ui(input, |ui| {
        let mut frame = HudFrame::new(plane, &mut rects, &mut events, &mut trace);
        draw_with(ui, &mut frame, ping_ms, || CLOCK);
    });
    trace
        .nodes
        .iter()
        .find(|node| node.id == ID)
        .and_then(|node| {
            node.paint.iter().find_map(|paint| match paint {
                UiPaintTrace::Text { value, .. } => Some(value.clone()),
                _ => None,
            })
        })
        .expect("server label text")
}

#[test]
fn views_cycle_server_time_ping_and_back() {
    // Arrange
    let view = ServerLabelView::default();

    // Act
    let cycle = [
        view,
        view.next(),
        view.next().next(),
        view.next().next().next(),
    ];

    // Assert
    assert_eq!(
        cycle,
        [
            ServerLabelView::Server,
            ServerLabelView::Time,
            ServerLabelView::Ping,
            ServerLabelView::Server,
        ]
    );
}

#[test]
fn time_view_uses_the_source_month_day_format() {
    // Arrange
    let clock = LocalClock {
        month: 12,
        day: 31,
        hour: 23,
        minute: 9,
    };

    // Act
    let text = time_text(clock);

    // Assert
    assert_eq!(text, "12月31日 23:09");
}

#[test]
fn ping_view_shows_milliseconds_or_a_placeholder() {
    // Arrange
    let (measured, waiting) = (Some(37), None);

    // Act
    let texts = (ping_text(measured), ping_text(waiting));

    // Assert
    assert_eq!(texts, ("PING：37ms".to_owned(), "PING：--".to_owned()));
}

#[test]
fn server_view_does_not_read_the_clock() {
    // Arrange
    let clock = || -> LocalClock { panic!("server view must not sample the clock") };

    // Act
    let text = label_text(ServerLabelView::Server, clock, Some(5));

    // Assert
    assert_eq!(text, SERVER_LABEL);
}

#[test]
fn clicking_the_label_cycles_its_rendered_text() {
    // Arrange
    let context = egui::Context::default();
    let _ = frame_text(&context, false, Some(18));

    // Act
    let texts: Vec<String> = (0..4)
        .map(|_| frame_text(&context, true, Some(18)))
        .collect();

    // Assert
    assert_eq!(
        texts,
        ["3月7日 09:05", "PING：18ms", SERVER_LABEL, "3月7日 09:05"]
    );
}

#[test]
fn utc_fallback_converts_unix_seconds_to_a_civil_date() {
    // Arrange: 2024-02-29 13:45:00 UTC.
    let seconds = 1_709_214_300;

    // Act
    let clock = local_time::utc(seconds);

    // Assert
    assert_eq!(
        clock,
        LocalClock {
            month: 2,
            day: 29,
            hour: 13,
            minute: 45,
        }
    );
}
