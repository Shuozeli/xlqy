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

fn inventory_world_with_two_bag_items() -> WorldSnapshot {
    use xlqy_core::{ItemDef, ItemInstance, ItemKind};
    WorldSnapshot {
        item_defs: vec![
            ItemDef {
                definition_id: "item/covered".into(),
                name: "青铜剑".into(),
                kind: ItemKind::Weapon,
                ..Default::default()
            },
            ItemDef {
                definition_id: "item/exposed".into(),
                name: "金创药".into(),
                kind: ItemKind::Food,
                ..Default::default()
            },
        ]
        .into(),
        bag: vec![
            ItemInstance {
                i: 0,
                definition_id: "item/covered".into(),
                name: "青铜剑".into(),
                qty: 1,
                ..Default::default()
            },
            ItemInstance {
                i: 7,
                definition_id: "item/exposed".into(),
                name: "金创药".into(),
                qty: 3,
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

fn has_inventory_tooltip(trace: &UiRenderTree) -> bool {
    trace
        .nodes
        .iter()
        .any(|node| node.id == "inventory.tooltip")
}

fn inventory_tooltip_names(trace: &UiRenderTree, expected: &str) -> bool {
    trace.nodes.iter().any(|node| {
        node.id.starts_with("inventory.tooltip.line.")
            && node
                .components
                .text_value
                .as_deref()
                .is_some_and(|text| text.contains(expected))
    })
}

#[test]
fn interactive_map_guide_above_inventory_blocks_covered_slot_tooltip_without_blocking_exposed_slot()
{
    // Arrange: MapGuide (68..732, 26..524) covers bag slot 0 (497..533, 179..215)
    // and leaves bag slot 7 (756..792, 179..215) uncovered.
    let context = egui::Context::default();
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let world = inventory_world_with_two_bag_items();
    let mut model = UiModel::default();
    xlqy_core::reduce(&mut model, UiEvent::OpenWindow(WindowId::Inventory));
    let view = xlqy_core::build_view(&model, &world);
    let mut v3 = crate::screen_ui::v3_panels::V3HudState::default();
    v3.map_guide_open = true;
    let covered = egui::pos2(497.0 + 18.0, 179.0 + 18.0);
    let exposed = egui::pos2(756.0 + 18.0, 179.0 + 18.0);

    let mut run_frame = |input: Vec<egui::Event>| {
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
                crate::screen_ui::inventory::draw(
                    &context,
                    plane,
                    &ScreenAssets::default(),
                    &world,
                    view.inventory.as_ref().unwrap(),
                    false,
                    false,
                    &mut v3,
                    &mut interactive,
                    &mut events,
                    &mut trace,
                );
                crate::screen_ui::map_guide::draw(
                    &context,
                    plane,
                    None,
                    None,
                    &mut v3,
                    &mut interactive,
                    &mut events,
                    &mut trace,
                );
                context.move_to_top(egui::LayerId::new(
                    egui::Order::Foreground,
                    egui::Id::new("xlqy.v3.sheet.map_guide"),
                ));
            },
        );
        trace
    };

    // Warm up two frames so both Areas settle in egui memory with MapGuide on top.
    for _ in 0..2 {
        run_frame(Vec::new());
    }

    // Act
    let over_covered = run_frame(vec![egui::Event::PointerMoved(covered)]);
    let over_exposed = run_frame(vec![egui::Event::PointerMoved(exposed)]);

    // Assert
    assert!(
        !has_inventory_tooltip(&over_covered),
        "MapGuide covering bag slot 0 must suppress inventory tooltip bleed-through"
    );
    assert!(
        has_inventory_tooltip(&over_exposed) && inventory_tooltip_names(&over_exposed, "金创药"),
        "uncovered bag slot 7 must still display its inventory tooltip"
    );
}

#[test]
fn non_interactable_activity_hub_above_inventory_blocks_covered_slot_tooltip_without_blocking_exposed_slot()
{
    // Arrange: ActivityHub (.interactable(false), 16..564, 52..486) covers bag
    // slot 0 (497..533, 179..215) and leaves bag slot 7 (756..792, 179..215) exposed.
    let context = egui::Context::default();
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let world = inventory_world_with_two_bag_items();
    let mut model = UiModel::default();
    xlqy_core::reduce(&mut model, UiEvent::OpenWindow(WindowId::Inventory));
    xlqy_core::reduce(&mut model, UiEvent::OpenWindow(WindowId::ActivityHub));
    let view = xlqy_core::build_view(&model, &world);
    let mut v3 = crate::screen_ui::v3_panels::V3HudState::default();
    let covered = egui::pos2(497.0 + 18.0, 179.0 + 18.0);
    let exposed = egui::pos2(756.0 + 18.0, 179.0 + 18.0);

    let mut run_frame = |input: Vec<egui::Event>| {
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
                crate::screen_ui::inventory::draw(
                    &context,
                    plane,
                    &ScreenAssets::default(),
                    &world,
                    view.inventory.as_ref().unwrap(),
                    false,
                    false,
                    &mut v3,
                    &mut interactive,
                    &mut events,
                    &mut trace,
                );
                crate::screen_ui::activity_hub::draw(
                    &context,
                    plane,
                    view.activity_hub.as_ref().unwrap(),
                    0.0,
                    &mut interactive,
                    &mut events,
                    &mut trace,
                );
                super::apply(&context, &view.windows_open);
            },
        );
        trace
    };

    for _ in 0..2 {
        run_frame(Vec::new());
    }

    // Act
    let over_covered = run_frame(vec![egui::Event::PointerMoved(covered)]);
    let over_exposed = run_frame(vec![egui::Event::PointerMoved(exposed)]);

    // Assert
    assert!(
        !has_inventory_tooltip(&over_covered),
        "non-interactable ActivityHub covering bag slot 0 must suppress inventory tooltip bleed-through"
    );
    assert!(
        has_inventory_tooltip(&over_exposed) && inventory_tooltip_names(&over_exposed, "金创药"),
        "uncovered bag slot 7 must still display its inventory tooltip"
    );
}

#[test]
fn full_plane_hud_layer_never_occludes_inventory_hover() {
    // Arrange: xlqy.screen.hud is a full-plane .interactable(false) Foreground
    // Area that must never falsely block hover hints on windows beneath it.
    let context = egui::Context::default();
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let world = inventory_world_with_two_bag_items();
    let mut model = UiModel::default();
    xlqy_core::reduce(&mut model, UiEvent::OpenWindow(WindowId::Inventory));
    let view = xlqy_core::build_view(&model, &world);
    let mut v3 = crate::screen_ui::v3_panels::V3HudState::default();
    let slot0 = egui::pos2(497.0 + 18.0, 179.0 + 18.0);

    let mut run_frame = |input: Vec<egui::Event>| {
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
                crate::screen_ui::inventory::draw(
                    &context,
                    plane,
                    &ScreenAssets::default(),
                    &world,
                    view.inventory.as_ref().unwrap(),
                    false,
                    false,
                    &mut v3,
                    &mut interactive,
                    &mut events,
                    &mut trace,
                );
                egui::Area::new("xlqy.screen.hud".into())
                    .order(egui::Order::Foreground)
                    .interactable(false)
                    .fixed_pos(plane.origin)
                    .show(&context, |ui| {
                        ui.set_min_size(plane.rect.size());
                    });
                context.move_to_top(egui::LayerId::new(
                    egui::Order::Foreground,
                    egui::Id::new("xlqy.screen.hud"),
                ));
            },
        );
        trace
    };

    for _ in 0..2 {
        run_frame(Vec::new());
    }

    // Act
    let over_slot0 = run_frame(vec![egui::Event::PointerMoved(slot0)]);

    // Assert
    assert!(
        has_inventory_tooltip(&over_slot0) && inventory_tooltip_names(&over_slot0, "青铜剑"),
        "xlqy.screen.hud must never occlude inventory hover tooltips"
    );
}
