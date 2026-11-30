#![cfg(test)]
use super::*;
use crate::screen_ui::{assets::ScreenAssets, frame::ScreenFrame, root::SourcePlane};
use xlqy_core::{ItemDef, ItemInstance, ItemKind, UiModel, WindowId, WindowState, WorldSnapshot};
use xlqy_testkit::UiRenderTree;

#[test]
fn hovering_a_stored_item_paints_the_source_hint_like_store_onmousemove() {
    // Arrange: KmStore::OnMouseMove assigns m_HintItem from the warehouse grid
    // (Store.cpp:133) and Draw paints DrawHint. Slot 0 holds a known item.
    let context = egui::Context::default();
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let world = WorldSnapshot {
        item_defs: vec![ItemDef {
            definition_id: "item/stored".into(),
            name: "玄铁剑".into(),
            kind: ItemKind::Weapon,
            ..Default::default()
        }].into(),
        store: vec![ItemInstance {
            i: 0,
            definition_id: "item/stored".into(),
            name: "玄铁剑".into(),
            qty: 1,
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut model = UiModel::default();
    model.windows.insert(
        WindowId::Storage,
        WindowState {
            open: true,
            ..Default::default()
        },
    );
    model.z_order.push(WindowId::Storage);
    let view = xlqy_core::build_view(&model, &world)
        .storage
        .expect("storage view");
    let slot = layout::slot(0);
    let render = |input: Vec<egui::Event>| {
        let mut trace = UiRenderTree::default();
        let mut events = Vec::new();
        let _ = context.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events: input,
                ..Default::default()
            },
            |ui| {
                let mut interactive = Vec::new();
                let mut frame = ScreenFrame::new(plane, &mut interactive, &mut events, &mut trace);
                super::view::draw(ui, &mut frame, &ScreenAssets::default(), &world, &view);
            },
        );
        trace
    };
    let point = egui::pos2(slot.0 + slot.2 / 2.0, slot.1 + slot.3 / 2.0);

    // Act
    let away = render(Vec::new());
    let over = render(vec![egui::Event::PointerMoved(point)]);

    // Assert
    assert!(!away.nodes.iter().any(|node| node.id == "storage.tooltip"));
    assert!(
        over.nodes.iter().any(|node| node.id == "storage.tooltip"),
        "hovering a stored item must paint the original hint"
    );
    assert!(
        over.nodes
            .iter()
            .any(|node| node.id.starts_with("storage.tooltip.line.")
                && node
                    .components
                    .text_value
                    .as_deref()
                    .is_some_and(|text| text.contains("玄铁剑"))),
        "the hint must name the hovered item"
    );
}
