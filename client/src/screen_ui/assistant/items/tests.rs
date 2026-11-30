use crate::screen_ui::{frame::ScreenFrame, root::SourcePlane};
use bevy_egui::egui;
use xlqy_core::{assistant::items::*, ItemInstance, UiEvent, WorldSnapshot};
use xlqy_testkit::UiRenderTree;

fn render(
    context: &egui::Context,
    view: &ItemListView,
    input: Vec<egui::Event>,
) -> (UiRenderTree, Vec<UiEvent>) {
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let mut trace = UiRenderTree::default();
    let mut events = Vec::new();
    let mut interactive = Vec::new();
    let _ = context.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            events: input,
            ..Default::default()
        },
        |_ui| {
            let id = egui::Id::new("xlqy.screen.assistant");
            egui::Area::new(id)
                .order(egui::Order::Foreground)
                .fixed_pos(egui::Pos2::ZERO)
                .show(context, |ui| {
                    let mut frame =
                        ScreenFrame::new(plane, &mut interactive, &mut events, &mut trace);
                    super::draw(ui, &mut frame, view);
                });
            // Match root::draw_screen's production typed-window stacking.
            // Central-panel-only tests missed a popup hidden below this raise.
            context.move_to_top(egui::LayerId::new(egui::Order::Foreground, id));
        },
    );
    (trace, events)
}

fn target(context: &egui::Context, view: &ItemListView, id: &str) -> egui::Pos2 {
    render(context, view, Vec::new());
    let (trace, _) = render(context, view, Vec::new());
    let node = trace.nodes.iter().find(|node| node.id == id).unwrap();
    assert!(node.visible);
    let r = node.rect.as_ref().unwrap();
    egui::pos2(
        (r.x as f32 + r.width as f32 / 2.0) / 100.0,
        (r.y as f32 + r.height as f32 / 2.0) / 100.0,
    )
}

fn click(context: &egui::Context, view: &ItemListView, point: egui::Pos2) -> Vec<UiEvent> {
    render(context, view, vec![egui::Event::PointerMoved(point)]);
    let mut all = Vec::new();
    for pressed in [true, false] {
        all.extend(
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
    all
}

fn selected() -> ItemListView {
    let world = WorldSnapshot {
        bag: vec![ItemInstance {
            i: 43,
            definition_id: "item/43".into(),
            name: "原版物品".into(),
            qty: 3,
            ..Default::default()
        }],
        ..Default::default()
    };
    project_items(
        &ItemListModel {
            container: ItemContainer::Bag,
            selected: Some(ItemSelection {
                container: ItemContainer::Bag,
                item: world.bag[0].clone(),
            }),
            ..Default::default()
        },
        &world,
    )
}

#[test]
fn open_shop_button_shows_current_window_without_selecting_a_catalogue() {
    // Arrange
    let context = egui::Context::default();
    let view = ItemListView::default();
    let point = target(&context, &view, "assistant.items.open-shop");
    // Act
    let events = click(&context, &view, point);
    // Assert
    assert!(matches!(
        events.as_slice(),
        [UiEvent::OpenWindow(xlqy_core::WindowId::Shop)]
    ));
}

#[test]
fn view_ranking_pointer_opens_original_independent_window() {
    // Arrange
    let context = egui::Context::default();
    let view = ItemListView::default();
    let point = target(&context, &view, "assistant.items.open-ranking");
    // Act
    let events = click(&context, &view, point);
    // Assert
    assert!(matches!(
        events.as_slice(),
        [UiEvent::OpenWindow(xlqy_core::WindowId::TopTen)]
    ));
}

#[test]
fn use_and_sell_pointer_buttons_emit_captured_instance_not_display_row_zero() {
    for (id, operation) in [("use", ItemOperation::Use), ("sell", ItemOperation::Sell)] {
        // Arrange
        let context = egui::Context::default();
        let view = selected();
        let point = target(&context, &view, &format!("assistant.items.{id}"));
        // Act
        let events = click(&context, &view, point);
        // Assert
        assert!(
            matches!(events.as_slice(), [UiEvent::AssistantItems(ItemListEvent::Activate { operation: actual, expected })]
            if *actual == operation && expected.item.i == 43 && expected.item.qty == 3)
        );
    }
}

#[test]
fn row_pointer_selects_without_using_or_selling() {
    // Arrange
    let context = egui::Context::default();
    let view = selected();
    let point = target(&context, &view, "assistant.items.row.0.column.0");
    // Act
    let events = click(&context, &view, point);
    // Assert
    assert!(
        matches!(events.as_slice(), [UiEvent::AssistantItems(ItemListEvent::Select(selected))] if selected.item.i == 43)
    );
}

#[test]
fn shop_dropdown_lists_original_categories_and_click_emits_a_typed_selection() {
    // Arrange
    let context = egui::Context::default();
    let view = ItemListView::default();
    let dropdown = target(&context, &view, "assistant.items.shop");
    assert!(click(&context, &view, dropdown).is_empty());
    let (trace, _) = render(&context, &view, Vec::new());
    for index in 0..19 {
        assert!(trace
            .nodes
            .iter()
            .any(|n| n.id == format!("assistant.items.shop.{index}")));
    }
    let first = target(&context, &view, "assistant.items.shop.0");
    // Act
    let events = click(&context, &view, first);
    // Assert
    assert!(matches!(
        events.as_slice(),
        [UiEvent::AssistantItems(ItemListEvent::SelectShop(
            AssistantShop::Cloth
        ))]
    ));
}

#[test]
fn container_popup_keeps_pointer_priority_when_its_owner_is_raised_each_frame() {
    for (index, container) in ItemContainer::ALL.into_iter().enumerate() {
        // Arrange: a clickable item row underneath the open popup.
        let context = egui::Context::default();
        let mut view = selected();
        view.container = if container == ItemContainer::Bag {
            ItemContainer::Equipment
        } else {
            ItemContainer::Bag
        };
        let dropdown = target(&context, &view, "assistant.items.container");
        assert!(click(&context, &view, dropdown).is_empty());
        let option = target(
            &context,
            &view,
            &format!("assistant.items.container.{index}"),
        );
        // Act
        let events = click(&context, &view, option);
        // Assert: never a Select(item) from the row covered by the popup.
        assert!(matches!(events.as_slice(),
            [UiEvent::AssistantItems(ItemListEvent::Container(actual))] if *actual == container));
    }
}

#[test]
fn buttons_without_valid_bag_selection_are_disabled() {
    // Arrange
    let context = egui::Context::default();
    let view = ItemListView::default();
    let point = target(&context, &view, "assistant.items.use");
    // Act
    let events = click(&context, &view, point);
    // Assert
    assert!(events.is_empty());
}

#[test]
fn source_item_selectors_keep_the_dfm_113_by_20_hit_regions() {
    // Arrange
    let context = egui::Context::default();
    let view = ItemListView::default();

    // Act
    let (trace, _) = render(&context, &view, Vec::new());

    // Assert: Assistant.dfm ComboBox04 and ComboBox1 are both 113x20.
    for id in ["assistant.items.container", "assistant.items.shop"] {
        let rect = trace
            .nodes
            .iter()
            .find(|node| node.id == id)
            .unwrap_or_else(|| panic!("missing {id}"))
            .rect
            .as_ref()
            .unwrap();
        assert_eq!((rect.width, rect.height), (11_300, 2_000), "{id}");
    }
}
