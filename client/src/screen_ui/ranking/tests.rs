use super::*;
use xlqy_core::ranking::{RankingCategory, RankingEvent, RankingRow, RankingState};

fn render(
    context: &egui::Context,
    view: &RankingView,
    input: Vec<egui::Event>,
) -> (UiRenderTree, Vec<UiEvent>) {
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let mut trace = UiRenderTree::default();
    let mut events = Vec::new();
    let mut interactive = Vec::new();
    let _ = context.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            events: input,
            ..Default::default()
        },
        |_| {
            draw(
                context,
                SourcePlane::from_viewport(bounds),
                &ScreenAssets::default(),
                view,
                &mut interactive,
                &mut events,
                &mut trace,
            );
            context.move_to_top(crate::screen_ui::root::window_layer_id(
                xlqy_core::WindowId::TopTen,
            ));
        },
    );
    (trace, events)
}

fn pointer_click(context: &egui::Context, view: &RankingView, point: egui::Pos2) -> Vec<UiEvent> {
    render(context, view, vec![egui::Event::PointerMoved(point)]);
    let mut events = Vec::new();
    for pressed in [true, false] {
        events.extend(
            render(
                context,
                view,
                vec![egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                }],
            )
            .1,
        );
    }
    events
}

#[test]
fn original_panel_geometry_and_real_image_failure_are_observable() {
    // Arrange: no image loader, so a correct asset path is still not Loaded.
    let context = egui::Context::default();
    let view = RankingState::default().view();
    // Act
    let (trace, _) = render(&context, &view, Vec::new());
    // Assert
    let panel = trace
        .nodes
        .iter()
        .find(|node| node.id == "ranking.panel")
        .unwrap();
    let rect = panel.rect.as_ref().unwrap();
    assert_eq!(
        (rect.x, rect.y, rect.width, rect.height),
        (16000, 16000, 48000, 22400)
    );
    assert_eq!(
        panel.components.image_asset_state.as_deref(),
        Some("Failed")
    );
    assert!(panel
        .components
        .image_path
        .as_ref()
        .unwrap()
        .ends_with("ui/items/panel-top-ten_f000.png"));
    for index in 0..RankingCategory::ALL.len() {
        assert!(trace
            .nodes
            .iter()
            .any(|node| node.id == format!("ranking.category.{index}")));
    }
}

#[test]
fn every_source_category_emits_exact_typed_pointer_event() {
    for (index, category) in RankingCategory::ALL.into_iter().enumerate() {
        // Arrange
        let context = egui::Context::default();
        let view = RankingState::default().view();
        render(&context, &view, Vec::new());
        render(&context, &view, Vec::new());
        // Act
        let events = pointer_click(
            &context,
            &view,
            egui::pos2(190.0, 227.0 + index as f32 * 14.0),
        );
        // Assert
        assert!(
            matches!(events.as_slice(), [UiEvent::Ranking(RankingEvent::SelectCategory(actual))] if *actual == category)
        );
    }
}

#[test]
fn row_and_close_have_independent_pointer_targets() {
    for (point, expected) in [
        (
            egui::pos2(340.0, 227.0),
            UiEvent::Ranking(RankingEvent::SelectRow(0)),
        ),
        (
            egui::pos2(630.0, 177.0),
            UiEvent::CloseWindow(xlqy_core::WindowId::TopTen),
        ),
    ] {
        // Arrange
        let context = egui::Context::default();
        let mut state = RankingState::default();
        state
            .receive(
                RankingCategory::Level,
                vec![RankingRow {
                    cells: ["甲", "男", "道士", "80"].map(String::from),
                }],
            )
            .unwrap();
        let view = state.view();
        render(&context, &view, Vec::new());
        render(&context, &view, Vec::new());
        // Act
        let events = pointer_click(&context, &view, point);
        // Assert
        match expected {
            UiEvent::Ranking(expected) => assert!(
                matches!(events.as_slice(), [UiEvent::Ranking(actual)] if *actual == expected)
            ),
            UiEvent::CloseWindow(expected) => assert!(
                matches!(events.as_slice(), [UiEvent::CloseWindow(actual)] if *actual == expected)
            ),
            _ => panic!("unsupported test expectation"),
        }
    }
}

#[test]
fn source_scroll_down_is_not_disabled_when_all_categories_fit() {
    // Arrange
    let context = egui::Context::default();
    let view = RankingState::default().view();
    render(&context, &view, Vec::new());
    render(&context, &view, Vec::new());
    // Act
    let events = pointer_click(&context, &view, egui::pos2(287.0, 358.0));
    // Assert
    assert!(matches!(
        events.as_slice(),
        [UiEvent::Ranking(RankingEvent::ScrollCategories(1))]
    ));
}
