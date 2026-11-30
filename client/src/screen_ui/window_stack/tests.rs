use crate::screen_ui::{assets::ScreenAssets, assistant, root::SourcePlane, shop};
use bevy_egui::egui;
use xlqy_core::{AssistantTab, UiEvent, UiModel, WindowId, WorldSnapshot};
use xlqy_testkit::UiRenderTree;

fn render(
    context: &egui::Context,
    model: &UiModel,
    input: Vec<egui::Event>,
) -> (UiRenderTree, Vec<UiEvent>) {
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let world = WorldSnapshot::default();
    let view = xlqy_core::build_view(model, &world);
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
            for window in &view.windows_open {
                match window {
                    WindowId::Assistant => assistant::draw(
                        context,
                        plane,
                        &world,
                        view.assistant.as_ref().unwrap(),
                        &mut interactive,
                        &mut events,
                        &mut trace,
                    ),
                    WindowId::Shop => shop::draw(
                        context,
                        plane,
                        &ScreenAssets::default(),
                        view.shop.as_ref().unwrap(),
                        &mut interactive,
                        &mut events,
                        &mut trace,
                    ),
                    _ => unreachable!(),
                }
            }
            super::apply(context, &view.windows_open);
        },
    );
    (trace, events)
}

#[test]
fn reopening_assistant_above_existing_shop_routes_click_to_its_button() {
    // Arrange: create assistant first, then shop, then reopen assistant (real E2E failure order).
    let context = egui::Context::default();
    let mut model = UiModel::default();
    xlqy_core::reduce(&mut model, UiEvent::AssistantTab(AssistantTab::Items));
    for event in [
        UiEvent::OpenWindow(WindowId::Assistant),
        UiEvent::OpenWindow(WindowId::Shop),
        UiEvent::CloseWindow(WindowId::Assistant),
        UiEvent::OpenWindow(WindowId::Assistant),
    ] {
        xlqy_core::reduce(&mut model, event);
        for _ in 0..3 {
            render(&context, &model, Vec::new());
        }
    }
    let (trace, _) = render(&context, &model, Vec::new());
    let node = trace
        .nodes
        .iter()
        .find(|n| n.id == "assistant.items.open-shop")
        .unwrap();
    let r = node.rect.as_ref().unwrap();
    let point = egui::pos2(
        (r.x as f32 + r.width as f32 / 2.0) / 100.0,
        (r.y as f32 + r.height as f32 / 2.0) / 100.0,
    );
    render(&context, &model, vec![egui::Event::PointerMoved(point)]);
    // Act: ordinary pointer click in the overlapping area.
    let mut events = Vec::new();
    for pressed in [true, false] {
        events.extend(
            render(
                &context,
                &model,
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
    // Assert: not the covered shop repair button, nor a lost click.
    assert!(
        matches!(events.as_slice(), [UiEvent::OpenWindow(WindowId::Shop)]),
        "click must reach assistant, not covered shop"
    );
    let top = context.memory(|memory| memory.areas().top_layer_id(egui::Order::Foreground));
    assert_eq!(
        top,
        Some(crate::screen_ui::root::window_layer_id(WindowId::Assistant))
    );
}
