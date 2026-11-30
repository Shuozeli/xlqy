use bevy_egui::egui;
use xlqy_core::{UiEvent, UiModel, WindowId};
use xlqy_testkit::UiRenderTree;

use crate::screen_ui::{hud, root::SourcePlane};

fn frame(
    context: &egui::Context,
    bounds: egui::Rect,
    time: f64,
    events: Vec<egui::Event>,
) -> Vec<UiEvent> {
    let world = crate::ui::WorldSnapshot::default();
    let model = UiModel::default();
    let mut emitted = Vec::new();
    let mut trace = UiRenderTree::default();
    let _ = context.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            time: Some(time),
            events,
            ..Default::default()
        },
        |_| {
            hud::draw(
                context,
                SourcePlane::from_viewport(bounds),
                &world,
                &model,
                &Default::default(),
                time,
                &Default::default(),
                &hud::location::HudLocation {
                    map: String::new(),
                    position: (0.0, 0.0),
                    search: None,
                },
                &Default::default(),
                &mut Vec::new(),
                &mut emitted,
                &mut trace,
            );
        },
    );
    emitted
}

fn check_click(hover_frames: u32) {
    for size in [
        egui::vec2(800.0, 600.0),
        egui::vec2(1209.328125, 906.984375),
    ] {
        for held_frames in [2, 30] {
            // Arrange: render the full HUD, including tooltip/chat competing layers.
            let context = egui::Context::default();
            let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
            let point = SourcePlane::from_viewport(bounds)
                .rect(752.0, 535.0, 48.0, 11.0)
                .center();
            frame(&context, bounds, 0.0, vec![]);
            frame(&context, bounds, 0.016, vec![]);
            for index in 0..hover_frames {
                frame(
                    &context,
                    bounds,
                    0.032 + f64::from(index) / 60.0,
                    vec![egui::Event::PointerMoved(point)],
                );
            }
            let down_time = 0.032 + f64::from(hover_frames) / 60.0;
            let button = |pressed| egui::Event::PointerButton {
                pos: point,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            // Act: a single pointer down, held frames, then one pointer up.
            let mut actual = frame(
                &context,
                bounds,
                down_time,
                vec![egui::Event::PointerMoved(point), button(true)],
            );
            for i in 1..held_frames {
                actual.extend(frame(
                    &context,
                    bounds,
                    down_time + f64::from(i) / 60.0,
                    vec![],
                ));
            }
            actual.extend(frame(
                &context,
                bounds,
                down_time + f64::from(held_frames) / 60.0,
                vec![button(false)],
            ));
            // Assert
            assert!(
                matches!(
                    actual.as_slice(),
                    [UiEvent::ToggleWindow(WindowId::Assistant)]
                ),
                "size={size:?}, hover_frames={hover_frames}, held_frames={held_frames}, event_count={}",
                actual.len()
            );
        }
    }
}

#[test]
fn real_hud_assistant_button_click_without_prior_hover() {
    check_click(0);
}

#[test]
fn real_hud_assistant_button_click_on_tooltip_first_frame() {
    check_click(1);
}

#[test]
fn real_hud_assistant_button_click_after_tooltip_settles() {
    check_click(2);
}
