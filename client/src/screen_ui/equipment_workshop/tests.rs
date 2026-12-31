use std::sync::Arc;

use bevy_egui::egui;
use xlqy_core::equipment_upgrade::{
    EquipmentUpgradePreview, EquipmentUpgradeReply,
};
use xlqy_core::equipment_workshop::{
    view, EquipmentWorkshopUiEvent, WorkshopTab,
};
use xlqy_core::{EquipSlot, ItemDef, ItemInstance, UiEvent, WorldSnapshot};
use xlqy_testkit::UiRenderTree;

use crate::screen_ui::root::SourcePlane;

fn sample_world() -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    world.char.level = 70;
    world.char.gold = 900_000;
    world.char.numen = 80_000;
    world.item_defs = Arc::new(vec![ItemDef {
        definition_id: "item/weapon/shuangming".into(),
        name: "霜冥刃".into(),
        req: xlqy_core::item_catalogue::ItemReq {
            level: 60,
            ..Default::default()
        },
        ..ItemDef::default()
    }]);
    world.craft.push(ItemInstance {
        i: 0,
        definition_id: "item/weapon/shuangming".into(),
        name: "霜冥刃".into(),
        equippable: true,
        equip_slot: i64::from(EquipSlot::Weapon.to_idx()),
        item_class: 3,
        enchant: 5,
        qty: 1,
        ..ItemInstance::default()
    });
    world.equipment_workshop.staged_origin = Some(xlqy_core::SlotRef::Equip(EquipSlot::Weapon));
    world.bag.push(ItemInstance {
        i: 0,
        name: "强化宝石".into(),
        qty: 20,
        ..ItemInstance::default()
    });
    world
        .equipment_upgrade
        .receive(EquipmentUpgradeReply::Preview(EquipmentUpgradePreview::default()));
    world
}

fn render_once(
    ctx: &egui::Context,
    world: &WorldSnapshot,
    input_events: Vec<egui::Event>,
) -> (Vec<UiEvent>, UiRenderTree) {
    render_sized(ctx, world, input_events, egui::vec2(800.0, 600.0))
}

fn render_sized(
    ctx: &egui::Context,
    world: &WorldSnapshot,
    input_events: Vec<egui::Event>,
    size: egui::Vec2,
) -> (Vec<UiEvent>, UiRenderTree) {
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
    let plane = SourcePlane::from_viewport(bounds);
    let workshop = view(world).expect("workshop open");
    let mut interactive = Vec::new();
    let mut events = Vec::new();
    let mut trace = UiRenderTree::default();

    let raw = egui::RawInput {
        screen_rect: Some(bounds),
        events: input_events,
        ..Default::default()
    };
    let _ = ctx.run_ui(raw, |_| {
        super::draw(ctx, plane, world, &workshop, &mut interactive, &mut events, &mut trace);
    });
    (events, trace)
}

#[test]
fn workshop_renders_all_five_tabs_and_close_button_emits_close() {
    let mut world = sample_world();
    let ctx = egui::Context::default();
    for tab in WorkshopTab::ALL {
        world.equipment_workshop.active_tab = tab;
        let (_, trace) = render_once(&ctx, &world, Vec::new());
        assert!(trace.nodes.iter().any(|n| n.id == super::WINDOW));
        assert!(trace.nodes.iter().any(|n| n.id == "workshop.close"));
        assert!(trace.nodes.iter().any(|n| n.id == "workshop.tab.enhance"));
        assert!(trace.nodes.iter().any(|n| n.id == "workshop.tab.upgrade"));
        assert!(trace.nodes.iter().any(|n| n.id == "workshop.tab.inlay"));
        assert!(
            !trace.nodes.iter().any(|n| n.id == "workshop.tab.forge"),
            "XLQY 3.0 must hide retired 锻造神器 tab"
        );
        assert!(
            !trace.nodes.iter().any(|n| n.id == "workshop.tab.refine"),
            "XLQY 3.0 must hide retired 洗练 tab"
        );
    }

    // Clicking the header × emits EquipmentWorkshopUiEvent::Close
    let (_, trace) = render_once(&ctx, &world, Vec::new());
    let close = trace
        .nodes
        .iter()
        .find(|n| n.id == "workshop.close")
        .expect("close node");
    let r = close.rect.as_ref().expect("close rect");
    let center = egui::pos2(
        (r.x as f32 + r.width as f32 * 0.5) / 100.0,
        (r.y as f32 + r.height as f32 * 0.5) / 100.0,
    );
    let _ = render_once(&ctx, &world, vec![egui::Event::PointerMoved(center)]);
    let mut events = Vec::new();
    for pressed in [true, false] {
        let (ev, _) = render_once(
            &ctx,
            &world,
            vec![egui::Event::PointerButton {
                pos: center,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        events.extend(ev);
    }
    assert!(events
        .iter()
        .any(|e| matches!(e, UiEvent::EquipmentWorkshop(EquipmentWorkshopUiEvent::Close))));
}

#[test]
fn the_first_item_row_is_clickable_at_every_window_size() {
    // Arrange: egui rounds the row to whole pixels, so its edge can end up a
    // fraction outside the list (2026-12-16: dead first row at 1280x713).
    let world = sample_world();
    let sizes = [(800, 600), (1280, 713), (1366, 768), (1440, 789), (1920, 1009), (2560, 1329)];

    // Act
    let dead: Vec<_> = sizes
        .into_iter()
        .filter(|(width, height)| {
            let size = egui::vec2(*width as f32, *height as f32);
            let ctx = egui::Context::default();
            let _ = render_sized(&ctx, &world, Vec::new(), size);
            let (_, trace) = render_sized(&ctx, &world, Vec::new(), size);
            !trace.nodes.iter().any(|node| node.id == "workshop.item.0")
        })
        .collect();

    // Assert
    assert!(dead.is_empty(), "no clickable first row at {dead:?}");
}
