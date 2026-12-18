#![cfg(test)]
use super::*;
use bevy_egui::egui;
use xlqy_core::v3_ui::V3BagTab;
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
        }]
        .into(),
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
            anchor_x: 400,
            anchor_y: 300,
        });
    }
    model
}

fn render_inventory(
    world: &WorldSnapshot,
    assets: &ScreenAssets,
    v3: &mut V3HudState,
) -> UiRenderTree {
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
            view::draw(ui, &mut frame, assets, world, inventory, false, v3);
        },
    );
    trace
}

#[test]
fn v3_glass_inventory_renders_dual_tabs_actions_and_real_item_icons() {
    let assets = ScreenAssets::default();
    let mut world = world();
    world.char.gold = 125_300;
    std::sync::Arc::make_mut(&mut world.item_defs)[0].visual_asset_id =
        "ui/items/test-bag-icon.png".into();

    let mut v3 = V3HudState::default();
    let trace = render_inventory(&world, &assets, &mut v3);

    for id in [
        "window.Inventory",
        "window.Inventory.close",
        "inventory.gold",
        "inventory.vending",
        "inventory.lock",
        "inventory.sort",
        "inventory.secret_realm",
        "inventory.tab.items",
        "inventory.tab.equips",
        "inventory.cat.0",
        "inventory.bag.0",
        "inventory.bag.0.icon",
    ] {
        assert!(
            trace.nodes.iter().any(|n| n.id == id),
            "missing glass inventory semantic node {id}"
        );
    }

    let icon = trace
        .nodes
        .iter()
        .find(|n| n.id == "inventory.bag.0.icon")
        .expect("bag item icon");
    assert!(icon.components.image_present);
    assert!(icon.components.image_path.is_some());

    // Switch to Equipment tab and verify 寻道大千 controls, 仅24h附魔 toggle & recycle CTA
    v3.active_bag_tab = V3BagTab::Equipment;
    let eq_trace = render_inventory(&world, &assets, &mut v3);
    for id in [
        "inventory.equip.only_enchanted",
        "inventory.equip.recycle_all",
        "inventory.equip.save_filter",
        "inventory.filter.tier",
        "inventory.filter.affix",
        "inventory.filter.gold",
    ] {
        assert!(
            eq_trace.nodes.iter().any(|n| n.id == id),
            "missing equipment tab node {id}"
        );
    }

    // Must never overlap left-docked Shop/Storage/Character panels (x = 0..320)
    const LEFT_DOCK_RIGHT: f32 = 320.0;
    assert!(
        layout::WINDOW.0 >= LEFT_DOCK_RIGHT,
        "Inventory left ({}) must stay clear of 320px left-docked panels",
        layout::WINDOW.0
    );
    assert!(
        layout::WINDOW.0 + layout::WINDOW.2 <= 800.0,
        "Inventory right ({}) must fit inside 800px logical viewport",
        layout::WINDOW.0 + layout::WINDOW.2
    );
}

#[test]
fn the_open_item_menu_suppresses_the_bag_hint_without_stopping_the_hover() {
    let context = egui::Context::default();
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let world = world();
    let slot = layout::bag(0);
    let center = egui::pos2(slot.0 + slot.2 * 0.5, slot.1 + slot.3 * 0.5);

    let run = |menu_open: bool| {
        let view = xlqy_core::build_view(&model(menu_open, &world), &world);
        let inventory = view.inventory.as_ref().expect("inventory view");
        let mut trace = UiRenderTree::default();
        let mut events = Vec::new();
        let mut v3 = V3HudState::default();
        let _ = context.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events: vec![egui::Event::PointerMoved(center)],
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
                    inventory,
                    menu_open,
                    &mut v3,
                );
            },
        );
        trace
    };

    assert!(
        run(false).nodes.iter().any(|n| n.id == "inventory.tooltip"),
        "hovering a bag item shows its hint when the menu is closed"
    );
    assert!(
        !run(true).nodes.iter().any(|n| n.id == "inventory.tooltip"),
        "the open item menu suppresses the bag hint"
    );
}
