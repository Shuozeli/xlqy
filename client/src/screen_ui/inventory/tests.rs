#![cfg(test)]
use super::*;
use bevy_egui::egui;
use xlqy_core::{
    ItemDef, ItemInstance, ItemKind, ItemMenuState, SlotRef, UiModel, WindowId, WindowState,
    WorldSnapshot,
};
use xlqy_testkit::UiRenderTree;

fn world() -> WorldSnapshot {
    WorldSnapshot {
        item_defs: vec![ItemDef {
            definition_id: "item/bagged".into(),
            name: "玄铁剑".into(),
            kind: ItemKind::Weapon,
            ..Default::default()
        }].into(),
        bag: vec![ItemInstance {
            i: 0,
            definition_id: "item/bagged".into(),
            name: "玄铁剑".into(),
            qty: 1,
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn model(menu_open: bool, world: &WorldSnapshot) -> UiModel {
    let mut model = UiModel::default();
    model.windows.insert(
        WindowId::Inventory,
        WindowState {
            open: true,
            ..Default::default()
        },
    );
    model.z_order.push(WindowId::Inventory);
    if menu_open {
        let item = xlqy_core::slot_occupant(world, SlotRef::Bag(0)).expect("bag item");
        model.item_menu = Some(ItemMenuState {
            slot: SlotRef::Bag(0),
            item,
            // Anchored away from the hovered slot so the assertion is about
            // suppression, not about the menu covering the hint.
            anchor_x: 400,
            anchor_y: 300,
        });
    }
    model
}

fn render_inventory(world: &WorldSnapshot, assets: &ScreenAssets) -> UiRenderTree {
    let context = egui::Context::default();
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let view = xlqy_core::build_view(&model(false, world), world);
    let inventory = view.inventory.as_ref().expect("inventory view");
    let mut trace = UiRenderTree::default();
    let mut events = Vec::new();
    let _ = context.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            ..Default::default()
        },
        |ui| {
            let mut interactive = Vec::new();
            let mut frame = ScreenFrame::new(plane, &mut interactive, &mut events, &mut trace);
            view::draw(ui, &mut frame, assets, world, inventory, false);
        },
    );
    trace
}

#[test]
fn inventory_chrome_trace_uses_the_painted_uri_and_real_texture_state() {
    // Arrange
    let mut assets = ScreenAssets::default();
    let broken_uri = "xlqy://missing-inventory-panel.png";
    assets.windows["images"]["panel-inventory"] = broken_uri.into();
    let mut world = world();
    std::sync::Arc::make_mut(&mut world.item_defs)[0].visual_asset_id = "ui/items/test-bag-icon.png".into();

    // Act
    let trace = render_inventory(&world, &assets);

    // Assert
    let panel = trace
        .nodes
        .iter()
        .find(|node| node.id == "inventory.panel")
        .expect("panel node");
    assert!(panel.components.image_present);
    assert_eq!(panel.components.image_path.as_deref(), Some(broken_uri));
    assert_eq!(
        panel.components.image_asset_state.as_deref(),
        Some("Failed")
    );
    for id in [
        "window.Inventory.close",
        "inventory.gold-icon",
        "inventory.vending",
        "inventory.previous",
        "inventory.next",
        "inventory.sort",
        "inventory.bag.0.icon",
    ] {
        let node = trace.nodes.iter().find(|node| node.id == id).expect(id);
        assert!(
            node.components.image_present,
            "{id} painted without image observation"
        );
        assert!(
            node.components.image_path.is_some(),
            "{id} has no painted URI"
        );
        assert!(
            matches!(
                node.components.image_asset_state.as_deref(),
                Some("Loaded" | "Loading" | "Failed")
            ),
            "{id} has no actual texture state"
        );
    }
}

#[test]
fn missing_inventory_panel_declaration_does_not_claim_an_image_loaded() {
    // Arrange
    let mut assets = ScreenAssets::default();
    assets.windows["images"]["panel-inventory"] = serde_json::Value::Null;

    // Act
    let trace = render_inventory(&world(), &assets);

    // Assert
    let panel = trace
        .nodes
        .iter()
        .find(|node| node.id == "inventory.panel")
        .expect("panel semantic node");
    assert!(!panel.components.image_present);
    assert_eq!(panel.components.image_path, None);
    assert_eq!(panel.components.image_asset_state, None);
}

/// `Equip.cpp:169` is the only DrawHint call site in the original with a guard:
/// `if (m_HintItem && !m_ItemMenu.m_Visible)`. `m_ItemMenu` is a member of
/// `KmEquip` (`Equip.h:27`), so the rule belongs to the bag window alone — every
/// other item window paints its hint unconditionally. `KmEquip::OnMouseMove`
/// does not return early when the menu is visible (`Equip.cpp:326`), so the
/// hovered slot keeps being tracked; only the drawing stops.
#[test]
fn the_open_item_menu_suppresses_the_bag_hint_without_stopping_the_hover() {
    // Arrange
    let context = egui::Context::default();
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let world = world();
    let slot = layout::bag(0);
    let point = egui::pos2(slot.0 + slot.2 / 2.0, slot.1 + slot.3 / 2.0);
    let render = |menu_open: bool, input: Vec<egui::Event>| {
        let view = xlqy_core::build_view(&model(menu_open, &world), &world);
        let inventory = view.inventory.clone().expect("inventory view");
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
                view::draw(
                    ui,
                    &mut frame,
                    &ScreenAssets::default(),
                    &world,
                    &inventory,
                    view.item_menu.is_some(),
                );
            },
        );
        trace
    };
    let hint = |trace: &UiRenderTree| {
        trace
            .nodes
            .iter()
            .any(|node| node.id == "inventory.tooltip")
    };
    let slot_node =
        |trace: &UiRenderTree| trace.nodes.iter().any(|node| node.id == "inventory.bag.0");

    // Act
    render(false, Vec::new());
    let menu_closed = render(false, vec![egui::Event::PointerMoved(point)]);
    render(true, Vec::new());
    let menu_open = render(true, vec![egui::Event::PointerMoved(point)]);

    // Assert
    assert!(
        hint(&menu_closed),
        "hovering a bag item must paint the hint"
    );
    assert!(
        !hint(&menu_open),
        "the open item menu must suppress the hint (Equip.cpp:169)"
    );
    assert!(
        slot_node(&menu_open),
        "the bag grid itself keeps rendering and hit-testing while the menu is open"
    );
}

#[test]
fn the_lock_button_keeps_the_source_label_while_items_are_locked() {
    // Arrange
    let mut world = world();
    world.item_locked = true;

    // Act
    let trace = render_inventory(&world, &ScreenAssets::default());

    // Assert
    let label = trace
        .nodes
        .iter()
        .find(|node| node.id == "inventory.lock.label")
        .expect("lock label node");
    assert!(label.paint.iter().any(|paint| matches!(
        paint,
        xlqy_testkit::UiPaintTrace::Text { value, .. } if value == "加锁"
    )));
}
