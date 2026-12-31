use super::super::layout;
use crate::screen_ui::{frame::ScreenFrame, inventory};
use bevy_egui::egui;
use xlqy_core::{ShopKind, ShopView, UiEvent};
use xlqy_testkit::{UiImageMode, UiNodeKind, UiPaintTrace};

/// `KmShop::OnMouseDown` sells the picked item (Shop.cpp:150-157), while
/// `KmItemShop::OnMouseDown` ignores the click while an item is picked up
/// (ItemShop.cpp:124-126).
fn sell_carried(frame: &mut ScreenFrame<'_>, shop: &ShopView) {
    if shop.kind == ShopKind::Cash {
        return;
    }
    if let Some(carried) = &shop.carried_bag_item {
        frame.events.push(UiEvent::ShopSellRequested {
            shop_id: shop.shop_id.clone(),
            npc_id: shop.npc_id.clone(),
            bag_slot: carried.bag_slot,
            quantity: carried.quantity,
        });
    }
}

pub(crate) fn draw(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, shop: &ShopView) {
    // KmShop::OnMouseMove stores the hovered shelf item; KmShop::Draw paints it
    // after the list, so the hint is collected here and painted at the end.
    let mut hint = inventory::ItemHint::default();
    // KmItemList keeps background-grid rectangles separately from the loaded
    // item coordinates. It draws and hit-tests EVERY item, including y=110.
    for index in 0..64 {
        let source = layout::source_slot(index);
        let id = format!("shop.slot.{index}");
        let rect = frame.rect(source.0, source.1, source.2, source.3);
        let response = frame.interact(ui, &id, rect);
        if inventory::item_rect_hovered(ui, rect) {
            ui.painter().rect_stroke(
                rect,
                0.0,
                (frame.plane.scale, egui::Color32::from_rgb(0, 255, 0)),
                egui::StrokeKind::Inside,
            );
        }
        if response.clicked() {
            sell_carried(frame, shop);
        }
        frame.record(
            &id,
            "window.Shop",
            UiNodeKind::Button,
            source,
            Vec::new(),
            Some("typed_ui_event"),
        );
        frame.resolve_geometry(&id, None, Some(source));
    }
    for entry in &shop.items {
        let source = layout::declared_slot(entry.hud_x, entry.hud_y);
        let id = format!("shop.item.{}", entry.item_id);
        let rect = frame.rect(source.0, source.1, source.2, source.3);
        let response = frame.interact(ui, &id, rect);
        hint.observe(inventory::item_hovered(ui, &response, rect), source, || {
            entry.tooltip.clone()
        });
        if response.clicked() {
            if shop.carrying_item {
                sell_carried(frame, shop);
            } else if entry.available {
                frame.events.push(UiEvent::ShopBuyRequested {
                    shop_kind: shop.kind,
                    shop_id: shop.shop_id.clone(),
                    npc_id: shop.npc_id.clone(),
                    item_name: entry.item_name.clone(),
                    item_kind: entry.item_kind,
                });
            }
        }
        frame.record(
            &id,
            "window.Shop",
            UiNodeKind::Button,
            source,
            Vec::new(),
            Some("typed_ui_event"),
        );
        frame.resolve_geometry(&id, Some(source), Some(source));
        let icon_rect = (source.0 + 1.0, source.1 + 1.0, 35.0, 35.0);
        let rect = frame.rect(icon_rect.0, icon_rect.1, icon_rect.2, icon_rect.3);
        if let Some(painted) = inventory::paint_item(ui, frame.plane, rect, &entry.item) {
            let icon_id = format!("{id}.icon");
            frame.record(
                &icon_id,
                &id,
                UiNodeKind::Image,
                icon_rect,
                vec![UiPaintTrace::Image {
                    asset_id: entry.item.icon.clone(),
                    mode: UiImageMode::Exact,
                }],
                None,
            );
            frame.observe_image(&icon_id, painted.uri, painted.state);
            frame.resolve_geometry(&icon_id, Some(icon_rect), None);
        }
    }
    hint.paint(ui, frame, "shop", "window.Shop");
}
