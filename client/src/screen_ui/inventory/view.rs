use bevy_egui::egui;
use xlqy_core::{SlotRef, UiEvent, WindowId};
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

use crate::screen_ui::{assets::ScreenAssets, frame::ScreenFrame, source_text};

use super::widgets::{action_button, centered_text, image, image_button, text};
use super::{item, layout};

pub(super) const TEXT: egui::Color32 = egui::Color32::from_rgb(229, 221, 188);
const GOLD: egui::Color32 = egui::Color32::from_rgb(235, 203, 139);

pub fn draw(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    assets: &ScreenAssets,
    world: &xlqy_core::WorldSnapshot,
    view: &xlqy_core::InventoryView,
    item_menu_open: bool,
) {
    let mut hovered_tooltip = None;
    window(ui, frame);
    image(
        ui,
        frame,
        assets.image("panel-inventory"),
        "inventory.panel",
        "panel-inventory",
        layout::PANEL,
    );
    image_button(
        ui,
        frame,
        assets.image("button-close"),
        "window.Inventory.close",
        "button-close",
        layout::CLOSE,
        UiEvent::CloseWindow(WindowId::Inventory),
    );

    for (index, rect) in layout::ATTRIBUTES.into_iter().enumerate() {
        text(
            ui,
            frame,
            &format!("inventory.attribute.{index}"),
            rect,
            &view.attributes[index].to_string(),
            TEXT,
        );
    }
    image(
        ui,
        frame,
        assets.image("icon-gold"),
        "inventory.gold-icon",
        "icon-gold",
        layout::GOLD_ICON,
    );
    text(
        ui,
        frame,
        "inventory.gold",
        layout::GOLD_TEXT,
        &view.gold.to_string(),
        GOLD,
    );

    for (x, y, equip_slot) in layout::EQUIPMENT {
        let rect = (x, y, 35.0, 35.0);
        let item = view
            .equip
            .get(equip_slot.to_idx() as usize)
            .and_then(|cell| cell.item.as_ref());
        let slot_ref = SlotRef::Equip(equip_slot);
        hovered_tooltip = slot(
            ui,
            frame,
            &format!("inventory.equip.{}", equip_slot.to_idx()),
            rect,
            item,
            slot_ref,
            world,
            xlqy_core::slot_occupant(world, slot_ref),
            view.shop_service.as_ref(),
        )
        .or(hovered_tooltip);
    }
    for (local, cell) in view.bag.iter().enumerate().take(40) {
        let slot_ref = SlotRef::Bag(cell.index as u32);
        hovered_tooltip = slot(
            ui,
            frame,
            &format!("inventory.bag.{}", cell.index),
            layout::bag(local),
            cell.item.as_ref(),
            slot_ref,
            world,
            xlqy_core::slot_occupant(world, slot_ref),
            view.shop_service.as_ref(),
        )
        .or(hovered_tooltip);
    }
    action_button(
        ui,
        frame,
        assets.image("button-character"),
        "button-character",
        "inventory.vending",
        layout::VENDING,
        xlqy_core::tr!("摆摊"),
        true,
        UiEvent::OpenWindow(WindowId::VendingSeller),
    );
    action_button(
        ui,
        frame,
        assets.image("button-character"),
        "button-character",
        "inventory.lock",
        layout::LOCK,
        // `Equip.cpp:128` sets the label once; the click toggles by state.
        xlqy_core::tr!("加锁"),
        true,
        UiEvent::InventoryLockToggle {
            locked: world.item_locked,
        },
    );
    toolbar(ui, frame, assets, view);
    // `Equip.cpp:169` is the only DrawHint site in the original that is guarded:
    // `if (m_HintItem && !m_ItemMenu.m_Visible)`. `m_ItemMenu` belongs to
    // `KmEquip`, so no other item window suppresses its hint this way.
    // `KmEquip::OnMouseMove` still tracks the hovered slot while the menu is up;
    // only the drawing stops, which is why this guards the paint and not the
    // hover test above.
    if let Some((anchor, tooltip)) = hovered_tooltip.filter(|_| !item_menu_open) {
        item_tooltip(ui, frame, anchor, &tooltip, "inventory", "window.Inventory");
    }
}

fn window(_ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>) {
    frame.record(
        "window.Inventory",
        "ui.screen-tree",
        UiNodeKind::Window,
        layout::WINDOW,
        Vec::new(),
        Some("screen_input_capture"),
    );
    frame.resolve_geometry("window.Inventory", None, Some(layout::WINDOW));
    let window_rect = frame.rect(
        layout::WINDOW.0,
        layout::WINDOW.1,
        layout::WINDOW.2,
        layout::WINDOW.3,
    );
    frame.interactive_rects.push(window_rect);
}

fn toolbar(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    assets: &ScreenAssets,
    view: &xlqy_core::InventoryView,
) {
    let rect = frame.rect(
        layout::TOOLBAR.0,
        layout::TOOLBAR.1,
        layout::TOOLBAR.2,
        layout::TOOLBAR.3,
    );
    ui.painter().rect_filled(
        rect,
        0.0,
        egui::Color32::from_rgba_unmultiplied(10, 35, 39, 244),
    );
    ui.painter().rect_stroke(
        rect,
        0.0,
        (1.0, egui::Color32::from_rgb(111, 150, 142)),
        egui::StrokeKind::Inside,
    );
    frame.record(
        "inventory.toolbar",
        "window.Inventory",
        UiNodeKind::Panel,
        layout::TOOLBAR,
        Vec::new(),
        None,
    );
    let previous = view.bag_page > 0;
    let next = view.bag_page + 1 < view.bag_pages;
    for (id, label, rect, enabled, event) in [
        (
            "inventory.previous",
            xlqy_core::tr!("上页"),
            layout::PREVIOUS,
            previous,
            UiEvent::BagPage(view.bag_page.saturating_sub(1) as u32),
        ),
        (
            "inventory.next",
            xlqy_core::tr!("下页"),
            layout::NEXT,
            next,
            UiEvent::BagPage((view.bag_page + 1) as u32),
        ),
        (
            "inventory.sort",
            xlqy_core::tr!("整理"),
            layout::SORT,
            true,
            UiEvent::SortBag,
        ),
        (
            "inventory.recycle",
            xlqy_core::tr!("回收"),
            layout::RECYCLE,
            true,
            UiEvent::EquipmentRecycle(
                xlqy_core::equipment_recycle::EquipmentRecycleUiEvent::Open,
            ),
        ),
    ] {
        action_button(
            ui,
            frame,
            assets.image("button-character"),
            "button-character",
            id,
            rect,
            label,
            enabled,
            event,
        );
    }
    centered_text(
        ui,
        frame,
        "inventory.page",
        layout::PAGE,
        &format!("{}/{}", view.bag_page + 1, view.bag_pages),
        GOLD,
    );
}

fn slot(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    source: (f32, f32, f32, f32),
    value: Option<&xlqy_core::ItemView>,
    slot: SlotRef,
    world: &xlqy_core::WorldSnapshot,
    occupant: Option<xlqy_core::ItemRef>,
    shop_service: Option<&xlqy_core::ShopServiceContext>,
) -> Option<((f32, f32, f32, f32), xlqy_core::ItemTooltip)> {
    let rect = frame.rect(source.0, source.1, source.2, source.3);
    let response = frame.interact(ui, id, rect);
    let source_hovered = ui.input(|input| {
        input
            .pointer
            .hover_pos()
            .is_some_and(|position| rect.contains(position))
    });
    let hovered = response.hovered() || source_hovered;
    let painted_item = value.and_then(|value| item::paint(ui, frame.plane, rect, value));
    if hovered {
        ui.painter()
            .rect_stroke(rect, 0.0, (1.0, GOLD), egui::StrokeKind::Outside);
    }
    if response.clicked() {
        let service_accepts_slot = shop_service.is_some_and(|context| {
            matches!(slot, SlotRef::Bag(_))
                || (context.service == xlqy_core::ShopItemService::Repair
                    && matches!(slot, SlotRef::Equip(_)))
        });
        if service_accepts_slot && occupant.is_some() {
            let context = shop_service.expect("checked above");
            frame.events.push(UiEvent::ApplyShopService {
                service: context.service,
                slot,
                shop_id: context.shop_id.clone(),
                npc_id: context.npc_id.clone(),
            });
        } else if shop_service.is_none() {
            frame.events.push(UiEvent::SlotClicked {
                slot,
                occupant: occupant.clone(),
            });
        }
    }
    if response.secondary_clicked() {
        if let Some(occupant) = occupant {
            let position = response
                .hover_pos()
                .or_else(|| ui.input(|input| input.pointer.latest_pos()))
                .unwrap_or(rect.center());
            let anchor_x = ((position.x - frame.plane.origin.x) / frame.plane.scale).trunc() as i32;
            let anchor_y = ((position.y - frame.plane.origin.y) / frame.plane.scale).trunc() as i32;
            frame.events.push(UiEvent::OpenItemMenu {
                slot,
                occupant,
                anchor_x,
                anchor_y,
            });
        }
    }
    frame.record(
        id,
        "window.Inventory",
        UiNodeKind::Button,
        source,
        Vec::new(),
        Some("typed_ui_event"),
    );
    frame.resolve_geometry(id, value.map(|_| source), Some(source));
    if let (Some(value), Some(painted)) = (value, painted_item) {
        let icon_id = format!("{id}.icon");
        frame.record(
            &icon_id,
            id,
            UiNodeKind::Image,
            source,
            vec![UiPaintTrace::Image {
                asset_id: value.icon.clone(),
                mode: xlqy_testkit::UiImageMode::Exact,
            }],
            None,
        );
        frame.observe_image(&icon_id, painted.uri, painted.state);
        frame.resolve_geometry(&icon_id, Some(source), None);
    }
    (hovered && value.is_some())
        .then(|| xlqy_core::item_tooltip(world, slot))
        .flatten()
        .map(|tooltip| (source, tooltip))
}

pub fn draw_item_menu(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    menu: &xlqy_core::ItemMenuView,
) {
    const WIDTH: f32 = 54.0;
    const ROW_X: f32 = 3.0;
    const ROW_Y: f32 = 3.0;
    const ROW_WIDTH: f32 = 48.0;
    const ROW_HEIGHT: f32 = 20.0;
    // 146 px for the source's seven rows, 20 more for 批量使用.
    let height = 6.0 + ROW_HEIGHT * menu.rows.len() as f32;
    let source = (menu.x, menu.y, WIDTH, height);
    let rect = frame.rect(source.0, source.1, source.2, source.3);
    frame
        .interactive_rects
        .push(frame.plane.rect);
    ui.painter().rect_filled(
        rect,
        0.0,
        egui::Color32::from_rgba_unmultiplied(0, 0, 0, 237),
    );
    ui.painter().rect_stroke(
        rect,
        0.0,
        (1.0, egui::Color32::from_rgb(200, 200, 200)),
        egui::StrokeKind::Inside,
    );
    frame.record(
        "inventory.item-menu",
        "ui.screen-tree",
        UiNodeKind::Panel,
        source,
        Vec::new(),
        Some("modal_item_menu"),
    );
    frame.resolve_geometry("inventory.item-menu", Some(source), Some(source));
    for (position, row) in menu.rows.iter().enumerate() {
        let row_source = (
            menu.x + ROW_X,
            menu.y + ROW_Y + position as f32 * ROW_HEIGHT,
            ROW_WIDTH,
            ROW_HEIGHT,
        );
        let physical = frame.rect(row_source.0, row_source.1, row_source.2, row_source.3);
        let response = frame.interact(
            ui,
            &format!("inventory.item-menu.action.{}", row.index),
            physical,
        );
        let color = if response.hovered() {
            GOLD
        } else {
            egui::Color32::WHITE
        };
        let x = row_source.0 + (ROW_WIDTH - source_text::width(row.label)) * 0.5;
        source_text::paint(
            ui,
            frame.plane,
            frame.rect(x, row_source.1 + 4.0, 1.0, 1.0).min,
            &[(row.label, color)],
        );
        if response.clicked() {
            frame.events.push(UiEvent::ActivateItemMenu(row.index));
        }
        let id = format!("inventory.item-menu.action.{}", row.index);
        frame.record(
            &id,
            "inventory.item-menu",
            UiNodeKind::Button,
            row_source,
            vec![UiPaintTrace::Text {
                value: row.label.into(),
                role: "inventory.item-menu.action".into(),
                font_size_centi: 1200,
                color: format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b()),
            }],
            Some("typed_ui_event"),
        );
        frame.observe_interaction(
            &id,
            response.hovered(),
            response.is_pointer_button_down_on(),
        );
        frame.resolve_geometry(&id, Some(row_source), Some(row_source));
    }
    let clicked_outside = ui.input(|input| {
        input.pointer.any_click()
            && input
                .pointer
                .latest_pos()
                .is_some_and(|position| !rect.contains(position))
    });
    if clicked_outside || ui.input(|input| input.key_pressed(egui::Key::Escape)) {
        frame.events.push(UiEvent::CloseItemMenu);
    }
}

/// `W = 11 * FONT_WIDTH` (KmItem.cpp:331, 341).
pub(crate) const ITEM_HINT_WIDTH: f32 = 132.0;

/// KmItem::DrawHint (KmItem.cpp:329-337): right of the slot, flipped left of
/// it past the canvas edge, top-aligned with the slot.
pub(crate) fn item_tooltip(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    anchor: (f32, f32, f32, f32),
    tooltip: &xlqy_core::ItemTooltip,
    domain: &str,
    parent: &str,
) {
    let right = anchor.0 + anchor.2;
    let x = if right + ITEM_HINT_WIDTH > 800.0 {
        anchor.0 - ITEM_HINT_WIDTH
    } else {
        right
    };
    item_tooltip_at(ui, frame, (x, anchor.1), tooltip, domain, parent);
}

/// KmItem::DrawHintPos: the hint panel with its pen at source `(x, y)`.
pub(crate) fn item_tooltip_at(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    (x, y): (f32, f32),
    tooltip: &xlqy_core::ItemTooltip,
    domain: &str,
    parent: &str,
) {
    let lines = xlqy_core::item_hint::hint_lines(tooltip)
        .into_iter()
        .map(|line| (line.text, hint_color(line.tone)))
        .collect::<Vec<_>>();

    let width = ITEM_HINT_WIDTH;
    let height = lines.len() as f32 * 12.0;
    let source = (x, y, width, height);
    let rect = frame.rect(x, y, width, height);
    ui.painter().rect_filled(
        rect,
        0.0,
        egui::Color32::from_rgba_unmultiplied(0, 0, 0, 210),
    );
    let tooltip_id = format!("{domain}.tooltip");
    frame.record(
        &tooltip_id,
        parent,
        UiNodeKind::Panel,
        source,
        Vec::new(),
        None,
    );
    frame.resolve_geometry(&tooltip_id, Some(source), None);
    for (index, (value, color)) in lines.iter().enumerate() {
        let line = (x, y + index as f32 * 12.0, width, 12.0);
        let id = format!("{tooltip_id}.line.{index}");
        let size = source_text::paint(
            ui,
            frame.plane,
            frame.rect(line.0, line.1, line.2, line.3).min,
            &[(value.as_str(), *color)],
        );
        frame.record(
            &id,
            &tooltip_id,
            UiNodeKind::Text,
            line,
            vec![UiPaintTrace::Text {
                value: value.clone(),
                role: tooltip_id.clone(),
                font_size_centi: 1200,
                color: format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b()),
            }],
            None,
        );
        frame.observe_text(&id, value, 12.0, size);
    }
}

/// The source `KmItem::DrawHint` colour of a hint tone.
fn hint_color(tone: xlqy_core::item_hint::HintTone) -> egui::Color32 {
    use xlqy_core::item_hint::HintTone;
    const CLASS_COLORS: [egui::Color32; 7] = [
        egui::Color32::WHITE,
        egui::Color32::from_rgb(50, 255, 50),
        egui::Color32::from_rgb(0, 150, 255),
        egui::Color32::from_rgb(200, 0, 200),
        egui::Color32::from_rgb(255, 200, 0),
        egui::Color32::from_rgb(250, 250, 0),
        egui::Color32::from_rgb(255, 77, 0),
    ];
    match tone {
        HintTone::White => egui::Color32::WHITE,
        HintTone::Red => egui::Color32::from_rgb(255, 0, 0),
        HintTone::Yellow => egui::Color32::from_rgb(255, 255, 0),
        HintTone::Cyan => egui::Color32::from_rgb(0, 255, 255),
        HintTone::Blue => egui::Color32::from_rgb(0, 150, 255),
        HintTone::Green => egui::Color32::from_rgb(50, 255, 50),
        HintTone::Purple => egui::Color32::from_rgb(200, 0, 200),
        HintTone::Class(index) => CLASS_COLORS[usize::from(index).min(6)],
        HintTone::Description => egui::Color32::from_rgb(128, 255, 128),
    }
}
