use bevy_egui::egui;
use xlqy_core::{ShopItemService, ShopKind, UiEvent, WindowId};
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

use crate::screen_ui::{assets::ScreenAssets, frame::ScreenFrame, source_text};

use super::layout;

const TEXT: egui::Color32 = egui::Color32::from_rgb(229, 221, 188);

pub fn draw(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    assets: &ScreenAssets,
    shop: &xlqy_core::ShopView,
) {
    let window = frame.rect(
        layout::WINDOW.0,
        layout::WINDOW.1,
        layout::WINDOW.2,
        layout::WINDOW.3,
    );
    frame.claim_surface(ui, "window.Shop", window);
    frame.record(
        "window.Shop",
        "ui.screen-tree",
        UiNodeKind::Window,
        layout::WINDOW,
        Vec::new(),
        Some("screen_input_capture"),
    );
    frame.resolve_geometry("window.Shop", None, Some(layout::WINDOW));
    image(
        ui,
        frame,
        assets.image("panel-shop"),
        "shop.panel",
        "panel-shop",
        layout::PANEL,
    );
    image_button(
        ui,
        frame,
        assets.image("button-close"),
        "window.Shop.close",
        "button-close",
        layout::CLOSE,
        UiEvent::CloseWindow(WindowId::Shop),
    );

    if shop.kind == ShopKind::Cash {
        // KmItemShop has the m_GoldNum readout instead of KmShop's mode and
        // service buttons. KmUiNode::Draw paints its child list before the
        // shelf and hint (ItemShop.cpp:94-101), so the hint stays on top.
        super::cash::draw(ui, frame, assets, shop.item_gold);
        super::items::draw(ui, frame, shop);
        return;
    }

    // Button[0] has no bitmap or text in Shop.cpp. It only restores csMove.
    invisible_button(
        ui,
        frame,
        "shop.mode.buy-sell",
        layout::MODE,
        UiEvent::SetShopService(None),
    );

    super::items::draw(ui, frame, shop);

    service_button(
        ui,
        frame,
        assets,
        "shop.identify",
        layout::IDENTIFY,
        xlqy_core::tr!("鉴定"),
        UiEvent::SetShopService(Some(ShopItemService::Identify)),
    );
    service_button(
        ui,
        frame,
        assets,
        "shop.repair",
        layout::REPAIR,
        xlqy_core::tr!("修理"),
        UiEvent::SetShopService(Some(ShopItemService::Repair)),
    );
    service_button(
        ui,
        frame,
        assets,
        "shop.identify-all",
        layout::IDENTIFY_ALL,
        xlqy_core::tr!("全鉴"),
        UiEvent::ApplyShopServiceAll {
            service: ShopItemService::Identify,
            shop_id: shop.shop_id.clone(),
            npc_id: shop.npc_id.clone(),
        },
    );
    service_button(
        ui,
        frame,
        assets,
        "shop.repair-all",
        layout::REPAIR_ALL,
        xlqy_core::tr!("全修"),
        UiEvent::ApplyShopServiceAll {
            service: ShopItemService::Repair,
            shop_id: shop.shop_id.clone(),
            npc_id: shop.npc_id.clone(),
        },
    );
}

fn service_button(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    assets: &ScreenAssets,
    id: &str,
    source: (f32, f32, f32, f32),
    label: &str,
    event: UiEvent,
) {
    let response = frame.interact(ui, id, frame.rect(source.0, source.1, source.2, source.3));
    if let Some(uri) = assets.image("button-character") {
        egui::Image::from_uri(uri)
            .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
            .fit_to_exact_size(frame.rect(source.0, source.1, source.2, source.3).size())
            .paint_at(ui, frame.rect(source.0, source.1, source.2, source.3));
    }
    let x = source.0 + ((source.2 - source_text::width(label)) * 0.5).max(0.0);
    let size = source_text::paint(
        ui,
        frame.plane,
        frame.rect(x, source.1 + 4.0, 1.0, 1.0).min,
        &[(label, TEXT)],
    );
    if response.clicked() {
        frame.events.push(event);
    }
    frame.record(
        id,
        "window.Shop",
        UiNodeKind::Button,
        source,
        Vec::new(),
        Some("typed_ui_event"),
    );
    frame.resolve_geometry(id, Some(source), Some(source));
    frame.record(
        format!("{id}.label"),
        id,
        UiNodeKind::Text,
        (x, source.1 + 4.0, source.2, 12.0),
        vec![UiPaintTrace::Text {
            value: label.into(),
            role: "shop.button".into(),
            font_size_centi: 1200,
            color: "#e5ddbc".into(),
        }],
        None,
    );
    frame.observe_text(&format!("{id}.label"), label, 12.0, size);
}

fn invisible_button(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    source: (f32, f32, f32, f32),
    event: UiEvent,
) {
    let response = frame.interact(ui, id, frame.rect(source.0, source.1, source.2, source.3));
    if response.clicked() {
        frame.events.push(event);
    }
    frame.record(
        id,
        "window.Shop",
        UiNodeKind::Button,
        source,
        Vec::new(),
        Some("typed_ui_event"),
    );
    frame.resolve_geometry(id, None, Some(source));
}

pub(super) fn image(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    uri: Option<&str>,
    id: &str,
    asset: &str,
    source: (f32, f32, f32, f32),
) {
    let observed_uri = uri.map(str::to_owned);
    if let Some(uri) = uri {
        egui::Image::from_uri(uri)
            .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
            .fit_to_exact_size(frame.rect(source.0, source.1, source.2, source.3).size())
            .paint_at(ui, frame.rect(source.0, source.1, source.2, source.3));
    }
    frame.record(
        id,
        "window.Shop",
        UiNodeKind::Image,
        source,
        vec![UiPaintTrace::Image {
            asset_id: asset.into(),
            mode: xlqy_testkit::UiImageMode::Exact,
        }],
        None,
    );
    frame.resolve_geometry(id, Some(source), None);
    if let Some(uri) = observed_uri {
        frame.observe_image(id, uri, "Loaded");
    }
}

fn image_button(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    uri: Option<&str>,
    id: &str,
    asset: &str,
    source: (f32, f32, f32, f32),
    event: UiEvent,
) {
    let observed_uri = uri.map(str::to_owned);
    let rect = frame.rect(source.0, source.1, source.2, source.3);
    let response = frame.interact(ui, id, rect);
    if let Some(uri) = uri {
        egui::Image::from_uri(uri)
            .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
            .fit_to_exact_size(rect.size())
            .paint_at(ui, rect);
    }
    if response.clicked() {
        frame.events.push(event);
    }
    frame.record(
        id,
        "window.Shop",
        UiNodeKind::Button,
        source,
        vec![UiPaintTrace::Image {
            asset_id: asset.into(),
            mode: xlqy_testkit::UiImageMode::Exact,
        }],
        Some("typed_ui_event"),
    );
    frame.resolve_geometry(id, Some(source), Some(source));
    if let Some(uri) = observed_uri {
        frame.observe_image(id, uri, "Loaded");
    }
}
