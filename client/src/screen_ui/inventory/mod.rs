pub(crate) mod filter_modal;
mod hint;
mod icons;
mod item;
pub(crate) mod layout;
#[cfg(test)]
mod tests;
mod view;
#[allow(dead_code)]
mod widgets;

use bevy_egui::egui;
use xlqy_testkit::UiRenderTree;

use crate::screen_ui::{
    assets::ScreenAssets, frame::ScreenFrame, root::SourcePlane, v3_panels::V3HudState,
};

pub(crate) use hint::{item_hovered, item_rect_hovered, ItemHint};
pub(crate) use item::paint as paint_item;
pub(crate) use view::{
    item_tooltip as paint_item_tooltip, item_tooltip_at as paint_item_tooltip_at,
    item_tooltip_size,
};

#[allow(clippy::too_many_arguments)]
pub fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    assets: &ScreenAssets,
    world: &crate::ui::WorldSnapshot,
    inventory: &crate::ui::InventoryView,
    item_menu_open: bool,
    carrying: bool,
    v3: &mut V3HudState,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<crate::ui::UiEvent>,
    trace: &mut UiRenderTree,
) {
    // 界面缩放: the window places itself (design doc decision 37).
    let plane = plane.place_window(layout::WINDOW);
    let mut frame = ScreenFrame::new(plane, interactive_rects, events, trace);
    let window_rect = plane.rect(
        layout::WINDOW.0,
        layout::WINDOW.1,
        layout::WINDOW.2,
        layout::WINDOW.3,
    );
    egui::Area::new("xlqy.screen.inventory".into())
        .order(egui::Order::Foreground)
        .fixed_pos(window_rect.min)
        .show(context, |ui| {
            ui.set_min_size(window_rect.size());
            ui.set_max_size(window_rect.size());
            view::draw(
                ui,
                &mut frame,
                assets,
                world,
                inventory,
                item_menu_open,
                carrying,
                v3,
            );
        });
    if v3.v3_bag_menu.is_some() {
        view::draw_v3_bag_menu(context, world, plane, v3, interactive_rects, events, trace);
    }
}

#[cfg(test)]
pub fn draw_menu(
    context: &egui::Context,
    plane: SourcePlane,
    menu: &crate::ui::ItemMenuView,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<crate::ui::UiEvent>,
    trace: &mut UiRenderTree,
) {
    draw_menu_with_v3(context, plane, menu, None, None, interactive_rects, events, trace);
}

#[allow(clippy::too_many_arguments)]
pub fn draw_menu_with_v3(
    context: &egui::Context,
    plane: SourcePlane,
    menu: &crate::ui::ItemMenuView,
    world: Option<&crate::ui::WorldSnapshot>,
    v3: Option<&mut crate::screen_ui::v3_panels::V3HudState>,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<crate::ui::UiEvent>,
    trace: &mut UiRenderTree,
) {
    // Strict mutual exclusion: if a V3 bag menu is active this frame, do not
    // paint the ordinary item menu on top of it.
    if v3.as_ref().is_some_and(|state| state.v3_bag_menu.is_some()) {
        return;
    }
    // The menu's anchor is a point in the bag's placement (decision 37).
    let plane = plane.place_window(layout::WINDOW);
    let mut frame = ScreenFrame::new(plane, interactive_rects, events, trace);
    egui::Area::new("xlqy.screen.inventory.item-menu".into())
        .order(egui::Order::Tooltip)
        .fade_in(false)
        .fixed_pos(context.viewport_rect().min)
        .show(context, |ui| {
            ui.set_min_size(context.viewport_rect().size());
            view::draw_item_menu_with_v3(ui, &mut frame, menu, world, v3);
        });
}
