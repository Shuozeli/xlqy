//! The 8 by 5 grid of the bag page.

use super::*;

const GRID_COLUMNS: usize = 8;
/// Over a free cell that the ordinary bag does not have.
const NOT_A_PLACE: Color32 = Color32::from_rgba_premultiplied(4, 8, 10, 170);

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_grid(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: &xlqy_core::WorldSnapshot,
    view: &xlqy_core::InventoryView,
    v3: &mut V3HudState,
    paged_slots: &[Option<UnifiedEntry<'_>>],
    spatial_all_mode: bool,
    carrying: bool,
    hovered_card: &mut Option<HoverCard>,
    hovered_tooltip: &mut Option<(SourceRect, xlqy_core::ItemTooltip)>,
) {
    // 8. Unified 8×5 (40 slots/page) classic-scale grid.
    let s = frame.plane.scale;
    let total_pages = paged_slots.len().div_ceil(GRID_SLOTS).max(1);
    v3.item_bag_page = v3.item_bag_page.min(total_pages.saturating_sub(1));
    let page_start = v3.item_bag_page * GRID_SLOTS;
    let first_free_native = (0..NATIVE_BAG_SLOTS)
        .find(|idx| !world.bag.iter().any(|inst| inst.i as usize == *idx));
    // Cells after the 200 of the ordinary bag exist only for what is in 3.0's
    // own bag (百宝囊): a free one there is no free place.
    let past_ordinary_bag = spatial_all_mode && page_start >= NATIVE_BAG_SLOTS;

    for local in 0..GRID_SLOTS {
        let global = page_start + local;
        let cell_src = layout::bag(local);
        match paged_slots.get(global).and_then(Option::as_ref) {
            Some(UnifiedEntry::NativeBag {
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
            Some(UnifiedEntry::V3Equip(eq)) => {
                draw_v3_equip_cell(
                    ui,
                    frame,
                    world,
                    v3,
                    local,
                    cell_src,
                    eq,
                    carrying,
                    first_free_native,
                    hovered_card,
                );
            }
            Some(UnifiedEntry::V3Stack(st)) => {
                draw_v3_stack_cell(
                    ui,
                    frame,
                    world,
                    v3,
                    local,
                    cell_src,
                    st,
                    carrying,
                    first_free_native,
                    hovered_card,
                );
            }
            None => {
                // Clean empty slot on panel-inventory artwork; ALWAYS clickable!
                // In spatial `全部` Page 0 mode, clicking cell `local` drops straight into
                // exact `SlotRef::Bag(local)` so unequipping & organizing preserves slot memory!
                let rect = frame.rect(cell_src.0, cell_src.1, cell_src.2, cell_src.3);
                let empty_id = if spatial_all_mode && v3.item_bag_page == 0 && local < NATIVE_BAG_SLOTS {
                    format!("inventory.bag.{local}")
                } else {
                    format!("inventory.bag.empty.{local}")
                };
                let resp = frame.interact(ui, &empty_id, rect);
                if past_ordinary_bag {
                    ui.painter().rect_filled(rect, CornerRadius::same((2.0 * s) as u8), NOT_A_PLACE);
                }
                if pointer_in(ui, &resp, rect) && carrying {
                    ui.painter().rect_stroke(
                        rect,
                        CornerRadius::same((2.0 * s) as u8),
                        Stroke::new(1.1, GOLD_BRIGHT),
                        StrokeKind::Inside,
                    );
                }
                if resp.clicked() {
                    let target_idx = if spatial_all_mode && v3.item_bag_page == 0 && local < NATIVE_BAG_SLOTS {
                        Some(local)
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
                    Some(if past_ordinary_bag { "not_a_place" } else { "empty_bag_drop_target" }),
                );
            }
        }
    }
    let last_row_is_free = paged_slots.len() <= page_start + GRID_SLOTS - GRID_COLUMNS;
    if past_ordinary_bag && last_row_is_free {
        let (x, y, _, height) = layout::bag(GRID_SLOTS - GRID_COLUMNS);
        let (right, _, width, _) = layout::bag(GRID_SLOTS - 1);
        let row = (x, y, right + width - x, height);
        let note = xlqy_core::tr!("这里是百宝囊，不是普通背包的空格");
        glass::text(ui, frame, row, (note, 9.4, GOLD_DIM), Align2::CENTER_CENTER);
        let paint = vec![glass::text_trace(note, "inventory.own-bag", 9.4, GOLD_DIM)];
        frame.record("inventory.own-bag", PARENT, UiNodeKind::Text, row, paint, None);
    }
}

/// Puts what the hand carries into a place of the ordinary bag.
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
            "普通背包已满（{}/{}），请先腾出一格",
            world.bag.len(),
            NATIVE_BAG_SLOTS
        )),
        None => return,
    };
    frame.events.push(event);
}
