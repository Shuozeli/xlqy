//! The 8 by 5 grid of the unified 1,000-slot bag page.

use super::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_grid(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: &xlqy_core::WorldSnapshot,
    view: &xlqy_core::InventoryView,
    v3: &mut V3HudState,
    paged_slots: &[Option<BagEntry>],
    spatial_all_mode: bool,
    carrying: bool,
    hovered_tooltip: &mut Option<(SourceRect, xlqy_core::ItemTooltip)>,
) {
    // 8×5 (40 slots/page) classic-scale grid across all 1,000 bag slots.
    let s = frame.plane.scale;
    let total_pages = paged_slots.len().div_ceil(GRID_SLOTS).max(1);
    v3.item_bag_page = v3.item_bag_page.min(total_pages.saturating_sub(1));
    let page_start = v3.item_bag_page * GRID_SLOTS;
    let mut occupied = [false; NATIVE_BAG_SLOTS];
    for item in &world.bag {
        if let Some(place) = occupied.get_mut(item.i as usize) {
            *place = true;
        }
    }
    let first_free_native = occupied.iter().position(|taken| !taken);

    for local in 0..GRID_SLOTS {
        let global = page_start + local;
        let cell_src = layout::bag(local);
        match paged_slots.get(global).and_then(Option::as_ref) {
            Some(BagEntry {
                slot_idx,
                item_view,
                ..
            }) => {
                let slot_ref = SlotRef::Bag(*slot_idx as u32);
                let tip = native_slot(
                    ui,
                    frame,
                    &format!("inventory.bag.{slot_idx}"),
                    cell_src,
                    Some(item_view),
                    slot_ref,
                    world,
                    xlqy_core::slot_occupant(world, slot_ref),
                    view.shop_service.as_ref(),
                    false,
                );
                *hovered_tooltip = tip.or(hovered_tooltip.take());
            }
            None => {
                // Every unfiltered page addresses the physical slot, including empty cells.
                let physical = spatial_all_mode && global < NATIVE_BAG_SLOTS;
                let rect = frame.rect(cell_src.0, cell_src.1, cell_src.2, cell_src.3);
                let empty_id = if physical {
                    format!("inventory.bag.{global}")
                } else {
                    format!("inventory.bag.empty.{local}")
                };
                let resp = frame.interact(ui, &empty_id, rect);
                if pointer_in(ui, &resp, rect) && carrying {
                    ui.painter().rect_stroke(
                        rect,
                        CornerRadius::same((2.0 * s) as u8),
                        Stroke::new(1.1, GOLD_BRIGHT),
                        StrokeKind::Inside,
                    );
                }
                if resp.clicked() {
                    let target_idx = if physical {
                        Some(global)
                    } else {
                        first_free_native
                    };
                    click_ordinary_place(frame, world, carrying, target_idx);
                }
                frame.record(
                    &empty_id,
                    PARENT,
                    UiNodeKind::Button,
                    cell_src,
                    Vec::new(),
                    Some("empty_bag_drop_target"),
                );
            }
        }
    }
}

/// Puts what the hand carries into a place of the bag.
pub(super) fn click_ordinary_place(
    frame: &mut ScreenFrame<'_>,
    world: &xlqy_core::WorldSnapshot,
    carrying: bool,
    place: Option<usize>,
) {
    let event = match place {
        Some(place) => {
            let slot = SlotRef::Bag(place as u32);
            UiEvent::SlotClicked { slot, occupant: xlqy_core::slot_occupant(world, slot) }
        }
        None if carrying => UiEvent::ShowNotice(xlqy_core::tr!(
            "背包已满（{}/{}），请先腾出一格",
            world.bag.len(),
            NATIVE_BAG_SLOTS
        )),
        None => return,
    };
    frame.events.push(event);
}
