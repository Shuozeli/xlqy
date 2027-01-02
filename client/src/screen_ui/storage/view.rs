use bevy_egui::egui;
use xlqy_core::{SlotRef, StoreGoldDirection, UiEvent, WindowId};
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

use crate::screen_ui::{assets::ScreenAssets, frame::ScreenFrame, inventory, source_text};

use super::layout;

const TEXT: egui::Color32 = egui::Color32::from_rgb(229, 221, 188);
const GOLD: egui::Color32 = egui::Color32::from_rgb(235, 203, 139);

pub fn draw(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    assets: &ScreenAssets,
    world: &xlqy_core::WorldSnapshot,
    view: &xlqy_core::StorageView,
) {
    frame.record(
        "window.Storage",
        "ui.screen-tree",
        UiNodeKind::Window,
        layout::WINDOW,
        Vec::new(),
        Some("screen_input_capture"),
    );
    frame.resolve_geometry("window.Storage", None, Some(layout::WINDOW));
    let window_rect = frame.rect(
        layout::WINDOW.0,
        layout::WINDOW.1,
        layout::WINDOW.2,
        layout::WINDOW.3,
    );
    frame.claim_surface(ui, "window.Storage", window_rect);
    image(
        ui,
        frame,
        assets.image("panel-store"),
        "storage.panel",
        "panel-store",
        layout::PANEL,
    );
    image_button(
        ui,
        frame,
        assets.image("button-close"),
        "window.Storage.close",
        "button-close",
        layout::CLOSE,
        UiEvent::CloseWindow(WindowId::Storage),
    );

    // KmStore::OnMouseMove stores the hovered slot; KmStore::Draw paints it last.
    let mut hint = inventory::ItemHint::default();
    super::controls::draw(ui, frame, view);
    for (local, cell) in view.slots.iter().enumerate() {
        let slot_ref = if view.selection.deposit == Some(true) {
            SlotRef::Bag(cell.index as u32)
        } else {
            SlotRef::Storage(cell.index as u32)
        };
        let rect = layout::slot(local);
        let physical = frame.rect(rect.0, rect.1, rect.2, rect.3);
        let response = frame.interact(ui, &format!("storage.slot.{}", cell.index), physical);
        if let Some(item) = cell.item.as_ref() {
            let s = frame.plane.scale;
            let (tier, flags) = crate::screen_ui::slot_aura::classify_item_view(item);
            crate::screen_ui::slot_aura::paint_slot_aura_back(ui, physical, 2.5 * s, s, tier, flags);
            inventory::paint_item(ui, frame.plane, physical, item);
            crate::screen_ui::slot_aura::paint_slot_aura_front(ui, physical, 2.5 * s, s, tier, flags);
        }
        let hovered = inventory::item_hovered(ui, &response, physical);
        hint.observe(hovered, rect, || {
            cell.item
                .as_ref()
                .and_then(|_| xlqy_core::item_tooltip(world, slot_ref))
        });
        if hovered {
            ui.painter().rect_stroke(
                physical,
                0.0,
                (frame.plane.scale, GOLD),
                egui::StrokeKind::Outside,
            );
        }
        if view.selection.picked.contains_key(&(cell.index as u16)) {
            ui.painter().rect_stroke(
                physical,
                2.0,
                (2.0 * frame.plane.scale, GOLD),
                egui::StrokeKind::Inside,
            );
            ui.painter().text(
                physical.left_top(),
                egui::Align2::LEFT_TOP,
                "✓",
                egui::FontId::proportional(14.0 * frame.plane.scale),
                GOLD,
            );
        }
        if response.clicked() {
            if view.selection.deposit.is_some() {
                if cell.item.is_some() && cell.guard != 0 {
                    frame
                        .events
                        .push(UiEvent::StorageEdit(xlqy_core::warehouse::Edit::Toggle(
                            vec![(cell.index as u16, cell.guard)],
                        )));
                }
            } else {
                frame.events.push(UiEvent::SlotClicked {
                    slot: slot_ref,
                    occupant: xlqy_core::slot_occupant(world, slot_ref),
                });
            }
        }
        let id = format!("storage.slot.{}", cell.index);
        frame.record(
            &id,
            "window.Storage",
            UiNodeKind::Button,
            rect,
            Vec::new(),
            Some("typed_ui_event"),
        );
        frame.resolve_geometry(&id, cell.item.as_ref().map(|_| rect), Some(rect));
    }

    image(
        ui,
        frame,
        assets.image("panel-gold"),
        "storage.gold-panel",
        "panel-gold",
        layout::GOLD_PANEL,
    );
    image(
        ui,
        frame,
        assets.image("icon-gold"),
        "storage.gold-icon",
        "icon-gold",
        layout::GOLD_ICON,
    );
    text(
        ui,
        frame,
        "storage.gold",
        layout::GOLD_TEXT,
        &view.store_gold.to_string(),
        GOLD,
    );
    button(
        ui,
        frame,
        assets.image("button-character"),
        "storage.deposit",
        layout::DEPOSIT,
        xlqy_core::tr!("存钱"),
        UiEvent::StoreGoldInputRequested {
            direction: StoreGoldDirection::Deposit,
            available: view.player_gold.max(0) as u64,
        },
    );
    button(
        ui,
        frame,
        assets.image("button-character"),
        "storage.withdraw",
        layout::WITHDRAW,
        xlqy_core::tr!("取钱"),
        UiEvent::StoreGoldInputRequested {
            direction: StoreGoldDirection::Withdraw,
            available: view.store_gold.max(0) as u64,
        },
    );
    hint.paint(ui, frame, "storage", "window.Storage");
}

fn paint(ui: &egui::Ui, uri: &str, rect: egui::Rect) {
    egui::Image::from_uri(uri)
        .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
        .fit_to_exact_size(rect.size())
        .paint_at(ui, rect);
}

fn image(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    uri: Option<&str>,
    id: &str,
    asset: &str,
    rect: (f32, f32, f32, f32),
) {
    if let Some(uri) = uri {
        paint(ui, uri, frame.rect(rect.0, rect.1, rect.2, rect.3));
    }
    frame.record(
        id,
        "window.Storage",
        UiNodeKind::Image,
        rect,
        vec![UiPaintTrace::Image {
            asset_id: asset.into(),
            mode: xlqy_testkit::UiImageMode::Exact,
        }],
        None,
    );
    if let Some(uri) = uri {
        frame.observe_image(id, uri.to_owned(), "Loaded");
    }
    frame.resolve_geometry(id, Some(rect), None);
}

fn image_button(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    uri: Option<&str>,
    id: &str,
    asset: &str,
    rect: (f32, f32, f32, f32),
    event: UiEvent,
) {
    let response = frame.interact(ui, id, frame.rect(rect.0, rect.1, rect.2, rect.3));
    if let Some(uri) = uri {
        paint(ui, uri, frame.rect(rect.0, rect.1, rect.2, rect.3));
    }
    if response.clicked() {
        frame.events.push(event);
    }
    frame.record(
        id,
        "window.Storage",
        UiNodeKind::Button,
        rect,
        vec![UiPaintTrace::Image {
            asset_id: asset.into(),
            mode: xlqy_testkit::UiImageMode::Exact,
        }],
        Some("typed_ui_event"),
    );
    if let Some(uri) = uri {
        frame.observe_image(id, uri.to_owned(), "Loaded");
    }
    frame.resolve_geometry(id, Some(rect), Some(rect));
}

fn button(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    uri: Option<&str>,
    id: &str,
    rect: (f32, f32, f32, f32),
    label: &str,
    event: UiEvent,
) {
    let response = frame.interact(ui, id, frame.rect(rect.0, rect.1, rect.2, rect.3));
    if let Some(uri) = uri {
        paint(ui, uri, frame.rect(rect.0, rect.1, rect.2, rect.3));
    }
    let x = rect.0 + (rect.2 - source_text::width(label)) * 0.5;
    source_text::paint(
        ui,
        frame.plane,
        frame.rect(x, rect.1 + 5.0, 1.0, 1.0).min,
        &[(label, TEXT)],
    );
    if response.clicked() {
        frame.events.push(event);
    }
    frame.record(
        id,
        "window.Storage",
        UiNodeKind::Button,
        rect,
        Vec::new(),
        Some("typed_ui_event"),
    );
    frame.resolve_geometry(id, Some(rect), Some(rect));
}

fn text(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    rect: (f32, f32, f32, f32),
    value: &str,
    color: egui::Color32,
) {
    let clipped: String = value.chars().take(10).collect();
    let size = source_text::paint(
        ui,
        frame.plane,
        frame.rect(rect.0, rect.1, 1.0, 1.0).min,
        &[(&clipped, color)],
    );
    frame.record(
        id,
        "window.Storage",
        UiNodeKind::Text,
        rect,
        vec![UiPaintTrace::Text {
            value: clipped.clone(),
            role: id.into(),
            font_size_centi: 1200,
            color: "ui.gold".into(),
        }],
        None,
    );
    frame.observe_text(id, &clipped, 12.0, size);
    frame.resolve_geometry(id, Some(rect), None);
}
