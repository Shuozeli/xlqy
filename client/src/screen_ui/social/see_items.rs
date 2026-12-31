//! 查看装备 (`KmSeeItem`, SeeItem.cpp): the inspected player's equipment and
//! bag grids with their item hints.
use bevy_egui::egui;
use xlqy_testkit::UiNodeKind;

use super::view::{text, TEXT};
use crate::screen_ui::frame::ScreenFrame;

pub(super) fn see_items(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    data: &crate::ui::UserDataView,
    world: &crate::ui::WorldSnapshot,
) {
    // KmSeeItem::Draw paints m_HintItem after both grids (SeeItem.cpp:72).
    let mut hint = crate::screen_ui::inventory::ItemHint::default();
    text(
        ui,
        frame,
        "team.inspect-items.name",
        "window.UserData",
        (20.0, 48.0, 120.0, 12.0),
        &data.name,
        TEXT,
    );
    const EQUIP: [(f32, f32); 10] = [
        (107.0, 53.0),
        (107.0, 94.0),
        (148.0, 75.0),
        (148.0, 119.0),
        (107.0, 136.0),
        (67.0, 94.0),
        (67.0, 136.0),
        (67.0, 52.0),
        (26.0, 119.0),
        (26.0, 75.0),
    ];
    for (index, (x, y)) in EQUIP.into_iter().enumerate() {
        inspect_item_slot(
            ui,
            frame,
            &mut hint,
            world,
            &format!("team.inspect-items.equip.{index}"),
            (x, y, 35.0, 35.0),
            true,
            index,
            data.equip.get(index).and_then(Option::as_ref),
        );
    }
    for index in 0..40 {
        let col = index % 8;
        let row = index / 8;
        inspect_item_slot(
            ui,
            frame,
            &mut hint,
            world,
            &format!("team.inspect-items.bag.{index}"),
            (
                7.0 + col as f32 * 37.0,
                179.0 + row as f32 * 37.0,
                35.0,
                35.0,
            ),
            false,
            index,
            data.bag.get(index).and_then(Option::as_ref),
        );
    }
    text(
        ui,
        frame,
        "team.inspect-items.gold",
        "window.UserData",
        (131.0, 370.0, 120.0, 12.0),
        &data.source.gold.to_string(),
        TEXT,
    );
    hint.paint(ui, frame, "team.inspect-items", "window.UserData");
}

#[allow(clippy::too_many_arguments)]
pub(super) fn inspect_item_slot(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    hint: &mut crate::screen_ui::inventory::ItemHint,
    world: &crate::ui::WorldSnapshot,
    id: &str,
    rect: (f32, f32, f32, f32),
    equip: bool,
    index: usize,
    item: Option<&crate::ui::ItemView>,
) {
    let painted = frame.rect(rect.0, rect.1, rect.2, rect.3);
    if let Some(item) = item {
        let s = frame.plane.scale;
        let (tier, flags) = crate::screen_ui::slot_aura::classify_item_view(item);
        crate::screen_ui::slot_aura::paint_slot_aura_back(ui, painted, 2.5 * s, s, tier, flags);
        crate::screen_ui::inventory::paint_item(ui, frame.plane, painted, item);
        crate::screen_ui::slot_aura::paint_slot_aura_front(ui, painted, 2.5 * s, s, tier, flags);
    }
    // KmSeeItem::OnMouseMove hit-tests these grids like any other item window.
    // The slot is not a command, so it is hit-tested without claiming a click.
    // UserData lives inside a `.interactable(false)` Area, where egui 0.35's
    // `rect_contains_pointer` skips the area and always returns false; use the
    // unified occlusion-aware hover helper so covered windows never bleed through.
    let hovered = crate::screen_ui::inventory::item_rect_hovered(ui, painted);
    if item.is_some() && hovered {
        hint.observe(true, rect, || {
            u32::try_from(index)
                .ok()
                .and_then(|index| xlqy_core::inspected_item_tooltip(world, equip, index))
        });
    }
    frame.record(
        id,
        "window.UserData",
        UiNodeKind::Slot,
        rect,
        Vec::new(),
        None,
    );
}
