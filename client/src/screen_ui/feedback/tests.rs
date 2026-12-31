use super::*;
use xlqy_core::feedback::project;
use xlqy_core::{reduce, ServerAction, UiModel};

const FACTS: &str = "native 3.0.2 · 60 fps";

fn open_model() -> UiModel {
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::OpenWindow(WindowId::Feedback));
    model
}

/// Draw one pass and reduce what the window asked for.
fn pass(context: &egui::Context, model: &mut UiModel, input: Vec<egui::Event>) -> (UiRenderTree, Vec<ServerAction>) {
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let (mut trace, mut events, mut interactive) = (UiRenderTree::default(), Vec::new(), Vec::new());
    let view = project(model);
    let raw = egui::RawInput { screen_rect: Some(bounds), events: input, ..Default::default() };
    let _ = context.run_ui(raw, |_| {
        let plane = SourcePlane::from_viewport(bounds);
        draw(context, plane, (Some(&view), FACTS), &mut interactive, &mut events, &mut trace);
        context.move_to_top(crate::screen_ui::root::window_layer_id(WindowId::Feedback));
    });
    let sent = events.into_iter().flat_map(|event| reduce(model, event)).collect();
    (trace, sent)
}

fn click(context: &egui::Context, model: &mut UiModel, src: SourceRect) -> Vec<ServerAction> {
    let pos = egui::pos2(src.0 + src.2 * 0.5, src.1 + src.3 * 0.5);
    let button = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    pass(context, model, vec![egui::Event::PointerMoved(pos)]);
    pass(context, model, vec![button(true)]);
    pass(context, model, vec![button(false)]).1
}

fn send_button() -> SourceRect {
    (X + WIDTH - 120.0, FOOTER_Y, 120.0, 26.0)
}

#[test]
fn a_written_text_is_sent_with_the_details_shown() {
    // Arrange
    let context = egui::Context::default();
    let mut model = open_model();
    pass(&context, &mut model, Vec::new());

    // Act
    let lower_edge = (TEXT.0, TEXT.1 + TEXT.3 - 20.0, TEXT.2, 10.0);
    click(&context, &mut model, lower_edge);
    pass(&context, &mut model, vec![egui::Event::Text("地图打不开".into())]);
    let sent = click(&context, &mut model, send_button());

    // Assert
    let [ServerAction::Feedback(request)] = sent.as_slice() else {
        panic!("not sent once: {sent:?}");
    };
    assert_eq!((request.text.as_str(), request.details.as_str()), ("地图打不开", FACTS));
}

#[test]
fn an_empty_text_has_a_dead_button() {
    // Arrange
    let context = egui::Context::default();
    let mut model = open_model();
    pass(&context, &mut model, Vec::new());

    // Act
    let sent = click(&context, &mut model, send_button());

    // Assert
    assert!(sent.is_empty());
}

#[test]
fn the_answer_of_the_server_is_shown() {
    // Arrange
    let context = egui::Context::default();
    let mut model = open_model();
    reduce(&mut model, UiEvent::Feedback(FeedbackEvent::Answer(FeedbackAnswer::Stored)));

    // Act
    let (trace, _) = pass(&context, &mut model, Vec::new());

    // Assert
    assert!(trace.nodes.iter().any(|node| node.id == "feedback.notice"));
}

#[test]
fn every_part_is_inside_the_sheet() {
    // Arrange
    let parts = [HINT, TEXT, DETAILS, NOTICE, send_button()];

    // Act
    let outside: Vec<_> = parts
        .iter()
        .filter(|part| {
            part.0 < SHEET.0
                || part.1 < SHEET.1 + 48.0
                || part.0 + part.2 > SHEET.0 + SHEET.2
                || part.1 + part.3 > SHEET.1 + SHEET.3
        })
        .collect();

    // Assert
    assert!(outside.is_empty(), "{outside:?}");
    assert!(parts.windows(2).all(|pair| pair[0].1 + pair[0].3 <= pair[1].1));
}
