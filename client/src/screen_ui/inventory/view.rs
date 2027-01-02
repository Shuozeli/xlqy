//! Classic-scale (`309×376` + `66px` extension) Unified Single Bag (`WindowId::Inventory`).
//!
//! Uses the original 4× HD `panel-inventory_f000.png` artwork so the 10 worn
//! equipment slots and the `8×5 = 40` unified single-bag grid share an exact
//! 1:1 `36×36` scale and stay neatly docked on the right (`x=490..799`), keeping
//! the center character and left-side shop/stall/storage windows 100% clear.
//!
//! All items — native bag items, V3 equipment, and V3 stackable items — live in
//! one unified auto-sorted grid with a single-row category filter strip
//! (`全部 / 装备 / 材料 / 丹药 / 宝石 / 卷轴 / 宠骑 / 任务`, zero `外观`).
//! Every empty slot is an interactive `SlotRef::Bag(first_free_native)` target
//! so unequipping worn gear or returning QuickItem bar items always succeeds.

use crate::screen_ui::guide_link;
use bevy_egui::egui::{self, Align2, Color32, CornerRadius, Pos2, Rect, Stroke, StrokeKind};
use xlqy_core::v3_ui::{
    classify_bag_item, format_compact_money_zh, format_money_commas, format_money_zh,
    format_remaining_duration_zh, UiEquipEntry, UiStackEntry, V3ActionRequest, V3ItemCategory,
};
use xlqy_core::{ItemKind, SlotRef, UiEvent, WindowId};
use xlqy_testkit::{UiNodeKind, UiPaintTrace, UiRenderTree};

use crate::screen_ui::activity_hub::fx;
use crate::screen_ui::glass::{self, SourceRect};
use crate::screen_ui::root::SourcePlane;
use crate::screen_ui::v3_panels::{
    money_color, tier_style, V3BagContextMenu, V3BagMenuTarget, V3HudState,
};
use crate::screen_ui::{assets::ScreenAssets, frame::ScreenFrame, source_text};

use super::icons::{self, HoverCard, InvIcon};
use super::{item, layout, widgets};

mod context_menu;
#[cfg(test)]
pub(super) use context_menu::MENU_BG;
mod entries;
mod footer;
mod grid;
mod item_menu;
mod slot;
mod toolbar;
mod tooltip;
mod v3_cells;
mod v3_menu;
use entries::{find_item_sprite_by_name, UnifiedEntry};
pub use item_menu::draw_item_menu_with_v3;
use slot::{native_slot, pointer_in, text_button};
use tooltip::hint_color;
pub(crate) use tooltip::{item_tooltip, item_tooltip_at, item_tooltip_size};
use v3_cells::{draw_v3_equip_cell, draw_v3_stack_cell};
pub use v3_menu::draw_v3_bag_menu;

const GOLD_BRIGHT: Color32 = Color32::from_rgb(232, 198, 122);
const GOLD_DIM: Color32 = Color32::from_rgb(176, 144, 84);
const BRONZE_EDGE: Color32 = Color32::from_rgb(126, 99, 54);
const BRONZE_SOFT: Color32 = Color32::from_rgba_premultiplied(116, 92, 50, 145);
const JADE_WELL: Color32 = Color32::from_rgba_premultiplied(10, 18, 22, 210);
const JADE_EXT_BG: Color32 = Color32::from_rgba_premultiplied(12, 20, 24, 244);
const JADE_BTN: Color32 = Color32::from_rgba_premultiplied(21, 37, 42, 226);
const JADE_BTN_HOVER: Color32 = Color32::from_rgba_premultiplied(34, 58, 65, 242);
const JADE_TAB_ACTIVE: Color32 = Color32::from_rgba_premultiplied(44, 70, 68, 244);
const GOLD_CTA_BG: Color32 = Color32::from_rgb(174, 132, 64);
const GOLD_CTA_HOVER: Color32 = Color32::from_rgb(206, 162, 86);
const IVORY_INK: Color32 = Color32::from_rgb(238, 230, 210);
const MUTED_JADE: Color32 = Color32::from_rgb(152, 172, 166);
const FAINT_JADE: Color32 = Color32::from_rgb(104, 122, 118);
const CYAN_ENCHANT: Color32 = Color32::from_rgb(112, 224, 232);

pub(super) const TEXT: Color32 = IVORY_INK;
const PARENT: &str = "window.Inventory";
const GRID_SLOTS: usize = 40;
const NATIVE_BAG_SLOTS: usize = xlqy_core::BAG_SLOT_COUNT as usize;
/// The number of taken places of a full ordinary bag.
const FULL_BAG: Color32 = Color32::from_rgb(240, 112, 96);

#[allow(clippy::too_many_arguments)]
pub fn draw(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    assets: &ScreenAssets,
    world: &xlqy_core::WorldSnapshot,
    view: &xlqy_core::InventoryView,
    item_menu_open: bool,
    carrying: bool,
    v3: &mut V3HudState,
) {
    let mut hovered_tooltip = None;
    let mut hovered_card: Option<HoverCard> = None;
    let s = frame.plane.scale;
    let win = layout::WINDOW;
    let win_rect = frame.rect(win.0, win.1, win.2, win.3);
    let _ = frame.interact(ui, PARENT, win_rect);
    frame.record(
        PARENT,
        "ui.screen-tree",
        UiNodeKind::Window,
        win,
        Vec::new(),
        Some("screen_input_capture"),
    );
    frame.resolve_geometry(PARENT, None, Some(win));

    // Refresh authoritative V3 state when inventory opens.
    if !v3.inventory_sync_open {
        v3.inventory_sync_open = true;
        frame.events.push(UiEvent::V3Action(V3ActionRequest::Status));
    }

    let live = crate::runtime::inbox::v3::latest();
    let money = view.gold.max(0) as u64;
    let v3_equips = live.as_ref().map(|st| st.equips.as_slice()).unwrap_or(&[]);
    let v3_items = live.as_ref().map(|st| st.items.as_slice()).unwrap_or(&[]);

    if !v3.filter_synced {
        if let Some(st) = live.as_ref() {
            v3.filter_min_tier = st.filter_min_tier.min(4);
            v3.filter_min_affixes = st.filter_min_affixes.min(4);
            v3.filter_min_gold_affixes = st.filter_min_gold_affixes.min(3);
            v3.filter_synced = true;
        }
    }

    // 1. Classic 309×376 panel-inventory artwork (fallback dark-jade frame in headless tests).
    let panel_rect = frame.rect(
        layout::PANEL.0,
        layout::PANEL.1,
        layout::PANEL.2,
        layout::PANEL.3,
    );
    ui.painter()
        .rect_filled(panel_rect, CornerRadius::same((4.0 * s) as u8), JADE_EXT_BG);
    widgets::image(
        ui,
        frame,
        assets.image("panel-inventory"),
        "inventory.panel",
        "panel-inventory",
        layout::PANEL,
    );
    widgets::image_button(
        ui,
        frame,
        assets.image("button-close"),
        "window.Inventory.close",
        "button-close",
        layout::CLOSE,
        UiEvent::CloseWindow(WindowId::Inventory),
    );
    guide_link::beside_close(ui, frame, PARENT, xlqy_core::guide_links::GuideTopic::Bag, layout::CLOSE);

    // 2. Classic 6 attribute values next to the artwork's labels.
    for (index, rect) in layout::ATTRIBUTES.into_iter().enumerate() {
        widgets::text(
            ui,
            frame,
            &format!("inventory.attribute.{index}"),
            rect,
            &view.attributes[index].to_string(),
            TEXT,
        );
    }

    footer::draw_footer(ui, frame, assets, world, money, &mut hovered_card);

    // 5. Classic 10 paper-doll equipment slots (36×36, matching 1:1 with the bag grid).
    for (x, y, equip_slot) in layout::EQUIPMENT {
        let cell_src = (x, y, layout::EQUIP_SLOT_SIZE, layout::EQUIP_SLOT_SIZE);
        let item_val = view
            .equip
            .get(equip_slot.to_idx() as usize)
            .and_then(|cell| cell.item.as_ref());
        let slot_ref = SlotRef::Equip(equip_slot);
        let tip = native_slot(
            ui,
            frame,
            &format!("inventory.equip.{}", equip_slot.to_idx()),
            cell_src,
            item_val,
            slot_ref,
            world,
            xlqy_core::slot_occupant(world, slot_ref),
            view.shop_service.as_ref(),
            true,
            &mut v3.v3_bag_menu,
        );
        hovered_tooltip = tip.or(hovered_tooltip);
    }

    toolbar::draw_filter_strip(ui, frame, v3, &mut hovered_card);

    let filter = entries::BagFilter {
        category: v3.item_category,
        keyword: v3.item_keyword.trim().to_lowercase(),
    };
    let paged_slots = entries::page_slots(world, view, v3_equips, v3_items, &filter);
    let total_pages = paged_slots.len().div_ceil(GRID_SLOTS).max(1);
    grid::draw_grid(
        ui,
        frame,
        world,
        view,
        v3,
        &paged_slots,
        filter.keeps_slots(),
        carrying,
        &mut hovered_card,
        &mut hovered_tooltip,
    );
    toolbar::draw_toolbar(ui, frame, v3, total_pages, &mut hovered_card);
    footer::draw_places(ui, frame, world.bag.len(), live.as_ref().map(|st| st.equips.len()));

    // 10. Floating hover tooltip rendered last above all cells & buttons.
    if !item_menu_open && v3.v3_bag_menu.is_none() {
        if let Some((anchor, tooltip)) = hovered_tooltip {
            item_tooltip(ui, frame, anchor, &tooltip, "inventory", PARENT);
        } else if let Some(card) = hovered_card {
            icons::paint_hover_card(ui, frame, &card, PARENT);
        }
    }
}
