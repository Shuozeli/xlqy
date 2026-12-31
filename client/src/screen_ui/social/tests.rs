#![cfg(test)]
use crate::screen_ui::{assets::ScreenAssets, root::SourcePlane};
use bevy_egui::egui;
use xlqy_core::{
    ItemDef, ItemInstance, ItemKind, TeamInspectionKind, UiModel, UserData, WindowId, WindowState,
    WorldSnapshot,
};
use xlqy_testkit::UiRenderTree;

/// `KmSeeItem::OnMouseMove` hit-tests the inspected player's equip grid and then
/// the carry grid (`SeeItem.cpp:76`), and `KmSeeItem::Draw` paints the hint after
/// both (`SeeItem.cpp:72`). Unlike the bag window this site has no
/// `m_ItemMenu` guard: another player's gear has no context menu.
#[test]
fn hovering_inspected_gear_paints_the_source_hint_like_seeitem_onmousemove() {
    // Arrange
    let context = egui::Context::default();
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let world = WorldSnapshot {
        item_defs: vec![ItemDef {
            definition_id: "item/seen".into(),
            name: "暗龙冠".into(),
            kind: ItemKind::Hat,
            ..Default::default()
        }].into(),
        userdata: UserData {
            inspection_kind: TeamInspectionKind::Equipment,
            name: "别的玩家".into(),
            equip: vec![ItemInstance {
                i: 0,
                definition_id: "item/seen".into(),
                name: "暗龙冠".into(),
                qty: 1,
                ..Default::default()
            }],
            ..Default::default()
        },
        ..Default::default()
    };
    let mut model = UiModel::default();
    model.windows.insert(
        WindowId::UserData,
        WindowState {
            open: true,
            ..Default::default()
        },
    );
    model.z_order.push(WindowId::UserData);
    let view = xlqy_core::build_view(&model, &world);
    // EQUIP[0] sits at source (107, 53, 35, 35); aim at its center and render
    // through `super::draw` (the real `.interactable(false)` egui::Area) so any
    // non-interactable hover regression is caught immediately.
    let point = egui::pos2(107.0 + 17.5, 53.0 + 17.5);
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
                super::draw(
                    ui.ctx(),
                    plane,
                    &ScreenAssets::default(),
                    WindowId::UserData,
                    &view,
                    &world,
                    &mut interactive,
                    &mut events,
                    &mut trace,
                );
            },
        );
        trace
    };
    let hint = |trace: &UiRenderTree| {
        trace
            .nodes
            .iter()
            .any(|node| node.id == "team.inspect-items.tooltip")
    };

    // Act
    let away = render(Vec::new());
    let over = render(vec![egui::Event::PointerMoved(point)]);

    // Assert
    assert!(
        !away.nodes.is_empty(),
        "the inspect panel must render at all"
    );
    assert!(
        !hint(&away),
        "no hint while the pointer is off every inspected slot"
    );
    assert!(hint(&over), "hovering inspected gear must paint the hint");
    assert!(
        over.nodes.iter().any(
            |node| node.id.starts_with("team.inspect-items.tooltip.line.")
                && node
                    .components
                    .text_value
                    .as_deref()
                    .is_some_and(|text| text.contains("暗龙冠"))
        ),
        "the hint must name the inspected item: {:?}",
        over.nodes
            .iter()
            .filter(|node| node.id.starts_with("team.inspect-items.tooltip"))
            .map(|node| (&node.id, &node.components.text_value))
            .collect::<Vec<_>>()
    );
}
