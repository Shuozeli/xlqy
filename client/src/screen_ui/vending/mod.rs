use bevy_egui::egui;
use xlqy_core::{ItemView, SlotRef, UiEvent, WindowId};
use xlqy_testkit::{UiImageMode, UiNodeKind, UiPaintTrace, UiRenderTree};

use crate::screen_ui::{
    assets::ScreenAssets, frame::ScreenFrame, inventory, root::SourcePlane, source_text,
};

mod messages;
pub use messages::draw as draw_messages;

const WINDOW: (f32, f32, f32, f32) = (0.0, 18.0, 309.0, 376.0);
const CLOSE: (f32, f32, f32, f32) = (289.0, 28.0, 15.0, 15.0);
const AD: (f32, f32, f32, f32) = (48.0, 362.0, 120.0, 13.0);
const AD_LABEL: (f32, f32, f32, f32) = (14.0, 362.0, 24.0, 13.0);
const SELLER_MESSAGE: (f32, f32, f32, f32) = (165.0, 358.0, 74.0, 20.0);
const BUYER_MESSAGE: (f32, f32, f32, f32) = (110.0, 360.0, 74.0, 20.0);
const TOGGLE: (f32, f32, f32, f32) = (230.0, 358.0, 74.0, 20.0);
const TEXT: egui::Color32 = egui::Color32::from_rgb(229, 221, 188);

fn slot(index: usize) -> (f32, f32, f32, f32) {
    (
        7.0 + (index % 8) as f32 * 37.0,
        58.0 + (index / 8) as f32 * 37.0,
        37.0,
        37.0,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn draw_seller(
    context: &egui::Context,
    plane: SourcePlane,
    assets: &ScreenAssets,
    world: &xlqy_core::WorldSnapshot,
    view: &xlqy_core::VendingSellerView,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<UiEvent>,
    trace: &mut UiRenderTree,
) {
    draw(
        context,
        plane,
        assets,
        world,
        Some(view),
        None,
        interactive_rects,
        events,
        trace,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn draw_buyer(
    context: &egui::Context,
    plane: SourcePlane,
    assets: &ScreenAssets,
    world: &xlqy_core::WorldSnapshot,
    view: &xlqy_core::VendingBuyerView,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<UiEvent>,
    trace: &mut UiRenderTree,
) {
    draw(
        context,
        plane,
        assets,
        world,
        None,
        Some(view),
        interactive_rects,
        events,
        trace,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    assets: &ScreenAssets,
    world: &xlqy_core::WorldSnapshot,
    seller: Option<&xlqy_core::VendingSellerView>,
    buyer: Option<&xlqy_core::VendingBuyerView>,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<UiEvent>,
    trace: &mut UiRenderTree,
) {
    let plane = plane.place_window(WINDOW); // 界面缩放 (design doc decision 37)
    let mut frame = ScreenFrame::new(plane, interactive_rects, events, trace);
    let id = if seller.is_some() { WindowId::VendingSeller } else { WindowId::VendingBuyer };
    egui::Area::new(format!("xlqy.screen.vending.{id:?}").into())
        .order(egui::Order::Foreground)
        .fixed_pos(plane.rect(0.0, 18.0, 309.0, 376.0).min)
        .show(context, |ui| {
            ui.set_min_size(plane.rect(0.0, 18.0, 309.0, 376.0).size());
            let window = frame.rect(WINDOW.0, WINDOW.1, WINDOW.2, WINDOW.3);
            frame.claim_surface(ui, &format!("window.{id:?}"), window);
            frame.record(
                format!("window.{id:?}"),
                "ui.screen-tree",
                UiNodeKind::Window,
                WINDOW,
                Vec::new(),
                Some("screen_input_capture"),
            );
            paint_image(
                ui,
                &mut frame,
                assets.image(if seller.is_some() {
                    "panel-vending"
                } else {
                    "panel-shop"
                }),
                "vending.panel",
                if seller.is_some() {
                    "panel-vending"
                } else {
                    "panel-shop"
                },
                WINDOW,
            );
            if button(
                ui,
                &mut frame,
                assets,
                "vending.close",
                &format!("window.{id:?}"),
                "button-close",
                CLOSE,
                None,
            ) {
                frame.events.push(UiEvent::CloseWindow(id));
            }

            let mut hovered = None;
            for index in 0..64 {
                let source = slot(index);
                let rect = frame.rect(source.0, source.1, source.2, source.3);
                let response = frame.interact(ui, &format!("vending.slot.{index}"), rect);
                let (instance, item, price) = if seller.is_some() {
                    let instance = world.sale.iter().find(|item| item.i == index as i64);
                    (
                        instance,
                        instance.map(|item| ItemView::from_instance(item, &world.item_defs)),
                        instance.map_or(0, |item| item.sale_price.max(0) as u64),
                    )
                } else {
                    let listing = world.vending.as_ref().and_then(|v| {
                        v.listings
                            .iter()
                            .find(|listing| usize::from(listing.slot) == index)
                    });
                    (
                        listing.map(|listing| &listing.item),
                        listing.map(|listing| {
                            ItemView::from_instance(&listing.item, &world.item_defs)
                        }),
                        listing.map_or(0, |listing| listing.unit_price),
                    )
                };
                if let Some(item) = item.as_ref() {
                    inventory::paint_item(
                        ui,
                        frame.plane,
                        frame.rect(source.0 + 1.0, source.1 + 1.0, 35.0, 35.0),
                        item,
                    );
                }
                if response.hovered() {
                    if let Some(instance) = instance {
                        hovered =
                            xlqy_core::item_instance_tooltip(world, instance).map(|mut tip| {
                                tip.sale_price = price as i64;
                                (source, tip)
                            });
                    }
                }
                if response.clicked() {
                    if seller.is_some() {
                        frame.events.push(UiEvent::SlotClicked {
                            slot: SlotRef::Sale(index as u32),
                            occupant: xlqy_core::slot_occupant(world, SlotRef::Sale(index as u32)),
                        });
                    } else if let (Some(view), Some(instance)) = (buyer, instance) {
                        frame.events.push(UiEvent::VendingBuyRequested {
                            seller_id: view.seller_id.clone(),
                            slot: index as u8,
                            available: instance.qty.max(1) as u16,
                            expected_unit_price: price,
                        });
                    }
                }
                if response.secondary_clicked() && seller.is_some() && instance.is_some() {
                    frame
                        .events
                        .push(UiEvent::VendingPriceInputRequested { slot: index as u8 });
                }
                frame.record(
                    format!("vending.slot.{index}"),
                    format!("window.{id:?}"),
                    UiNodeKind::Button,
                    source,
                    Vec::new(),
                    Some("typed_ui_event"),
                );
            }
            let advertisement = seller
                .map(|v| v.advertisement.as_str())
                .or_else(|| buyer.map(|v| v.advertisement.as_str()))
                .unwrap_or("");
            if seller.is_some() {
                paint_text(
                    ui,
                    &mut frame,
                    "vending.advertisement-label",
                    &format!("window.{id:?}"),
                    AD_LABEL,
                    xlqy_core::tr!("广告"),
                );
            }
            source_text::paint(
                ui,
                frame.plane,
                frame.rect(AD.0, AD.1, 1.0, 1.0).min,
                &[(advertisement, TEXT)],
            );
            if seller.is_some()
                && hit_button(
                    ui,
                    &mut frame,
                    "vending.advertisement",
                    &format!("window.{id:?}"),
                    AD,
                )
            {
                frame
                    .events
                    .push(UiEvent::VendingAdvertisementInputRequested);
            }
            let message = if seller.is_some() {
                SELLER_MESSAGE
            } else {
                BUYER_MESSAGE
            };
            if button(
                ui,
                &mut frame,
                assets,
                "vending.message",
                &format!("window.{id:?}"),
                "button-character",
                message,
                Some(xlqy_core::tr!("留言")),
            ) {
                let seller_id = seller
                    .map(|view| view.seller_id.clone())
                    .or_else(|| buyer.map(|view| view.seller_id.clone()))
                    .unwrap_or_default();
                frame
                    .events
                    .push(UiEvent::VendingMessagesRequested { seller_id });
            }
            if let Some(view) = seller {
                if button(
                    ui,
                    &mut frame,
                    assets,
                    "vending.toggle",
                    &format!("window.{id:?}"),
                    "button-character",
                    TOGGLE,
                    Some(if view.on_sale { xlqy_core::tr!("收摊") } else { "摆摊" }),
                ) {
                    frame.events.push(UiEvent::VendingToggleRequested {
                        on_sale: view.on_sale,
                    });
                }
            }
            if let Some((anchor, tooltip)) = hovered {
                inventory::paint_item_tooltip(
                    ui,
                    &mut frame,
                    anchor,
                    &tooltip,
                    "vending",
                    &format!("window.{id:?}"),
                );
            }
        });
}

fn button(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    assets: &ScreenAssets,
    id: &str,
    parent: &str,
    asset: &str,
    source: (f32, f32, f32, f32),
    label: Option<&str>,
) -> bool {
    let rect = frame.rect(source.0, source.1, source.2, source.3);
    let response = frame.interact(ui, id, rect);
    let pressed = response.is_pointer_button_down_on();
    // The source swaps frames synchronously on mouse-down. Prime both decoded
    // textures while the panel is idle so the first press cannot flash blank.
    for frame_index in 0..=1 {
        if let Some(uri) = assets.image_frame(asset, frame_index) {
            let _ = texture_state(ui.ctx(), uri);
        }
    }
    let uri = assets
        .image_frame(asset, usize::from(pressed))
        .or_else(|| assets.image(asset));
    if let Some(uri) = uri {
        egui::Image::from_uri(uri)
            .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
            .fit_to_exact_size(rect.size())
            .paint_at(ui, rect);
    }
    let mut paint = vec![UiPaintTrace::Image {
        asset_id: asset.into(),
        mode: UiImageMode::Exact,
    }];
    let text_size = label.map(|label| {
        let x = source.0 + (source.2 - source_text::width(label)) * 0.5;
        let size = source_text::paint(
            ui,
            frame.plane,
            frame.rect(x, source.1 + 4.0, 1.0, 1.0).min,
            &[(label, TEXT)],
        );
        paint.push(UiPaintTrace::Text {
            value: label.into(),
            role: id.into(),
            font_size_centi: 1200,
            color: "ui.text".into(),
        });
        size
    });
    frame.record(
        id,
        parent,
        UiNodeKind::Button,
        source,
        paint,
        Some("typed_ui_event"),
    );
    if let Some(uri) = uri {
        frame.observe_image(id, uri.to_owned(), texture_state(ui.ctx(), uri));
    }
    frame.observe_image_size(
        id,
        if asset == "button-close" {
            [15, 15]
        } else {
            [72, 19]
        },
    );
    frame.observe_interaction(id, response.hovered(), pressed);
    if let (Some(label), Some(size)) = (label, text_size) {
        frame.observe_text(id, label, 12.0, size);
    }
    frame.resolve_geometry(id, Some(source), Some(source));
    response.clicked()
}

fn hit_button(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    parent: &str,
    source: (f32, f32, f32, f32),
) -> bool {
    let response = frame.interact(ui, id, frame.rect(source.0, source.1, source.2, source.3));
    frame.record(
        id,
        parent,
        UiNodeKind::Button,
        source,
        Vec::new(),
        Some("typed_ui_event"),
    );
    frame.observe_interaction(id, response.hovered(), response.is_pointer_button_down_on());
    frame.resolve_geometry(id, None, Some(source));
    response.clicked()
}

fn paint_text(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    parent: &str,
    source: (f32, f32, f32, f32),
    value: &str,
) {
    let size = source_text::paint(
        ui,
        frame.plane,
        frame.rect(source.0, source.1, 1.0, 1.0).min,
        &[(value, TEXT)],
    );
    frame.record(
        id,
        parent,
        UiNodeKind::Text,
        source,
        vec![UiPaintTrace::Text {
            value: value.into(),
            role: id.into(),
            font_size_centi: 1200,
            color: "ui.text".into(),
        }],
        None,
    );
    frame.observe_text(id, value, 12.0, size);
    frame.resolve_geometry(id, Some(source), None);
}

fn paint_image(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    uri: Option<&str>,
    id: &str,
    asset: &str,
    source: (f32, f32, f32, f32),
) {
    if let Some(uri) = uri {
        egui::Image::from_uri(uri)
            .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
            .fit_to_exact_size(frame.rect(source.0, source.1, source.2, source.3).size())
            .paint_at(ui, frame.rect(source.0, source.1, source.2, source.3));
    }
    frame.record(
        id,
        "ui.screen-tree",
        UiNodeKind::Image,
        source,
        vec![UiPaintTrace::Image {
            asset_id: asset.into(),
            mode: UiImageMode::Exact,
        }],
        None,
    );
    if let Some(uri) = uri {
        frame.observe_image(id, uri.to_owned(), texture_state(ui.ctx(), uri));
    }
    frame.resolve_geometry(id, Some(source), None);
}

fn texture_state(context: &egui::Context, uri: &str) -> &'static str {
    match context.try_load_texture(
        uri,
        crate::screen_ui::root::sampling::ui_texture_options(),
        egui::load::SizeHint::default(),
    ) {
        Ok(egui::load::TexturePoll::Ready { .. }) => "Loaded",
        Ok(egui::load::TexturePoll::Pending { .. }) => "Loading",
        Err(_) => "Failed",
    }
}
