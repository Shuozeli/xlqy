//! The places of a stall.

use super::*;

/// The place under the mouse and what to say about its item.
type Hint = ((f32, f32, f32, f32), xlqy_core::ItemTooltip);

/// The 64 places of the stall; returns the hint of the one under the mouse.
pub(super) fn draw_slots(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    parent: &str,
    world: &xlqy_core::WorldSnapshot,
    seller: Option<&xlqy_core::VendingSellerView>,
    buyer: Option<&xlqy_core::VendingBuyerView>,
) -> Option<Hint> {
    let s = frame.plane.scale;
    let mut hovered = None;
    let cell_cr = CornerRadius::same((3.5 * s) as u8);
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

        let is_hovered = response.hovered();
        let occupied = item.is_some();
        let stall_aura = item.as_ref().map(crate::screen_ui::slot_aura::classify_item_view);
        let cell_cr_px = 3.5 * s;
        ui.painter().rect_filled(
            rect,
            cell_cr,
            if is_hovered { WELL_HOVER } else { WELL_BG },
        );
        if let Some((tier, flags)) = stall_aura {
            crate::screen_ui::slot_aura::paint_slot_aura_back(
                ui, rect, cell_cr_px, s, tier, flags,
            );
        }
        ui.painter().rect_stroke(
            rect,
            cell_cr,
            Stroke::new(
                if is_hovered { 1.15 * s } else { 0.75 * s },
                if is_hovered {
                    GOLD_BRIGHT
                } else if occupied {
                    BRONZE_EDGE
                } else {
                    BRONZE_SOFT
                },
            ),
            StrokeKind::Inside,
        );

        if let Some(item) = item.as_ref() {
            // Paint icon & stack count cleanly in the upper 23px zone above the 10.5px price bar
            // so quantity badges never collide with Chinese 亿/万/千 price tags.
            inventory::paint_item(
                ui,
                frame.plane,
                frame.rect(source.0 + 4.0, source.1 + 1.0, 26.0, 22.0),
                item,
            );
            let tag_h = 10.5 * s;
            let tag_rect = Rect::from_min_max(
                Pos2::new(rect.left() + 1.0 * s, rect.bottom() - tag_h),
                Pos2::new(rect.right() - 1.0 * s, rect.bottom() - 0.5 * s),
            );
            ui.painter().rect_filled(
                tag_rect,
                CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: (3.0 * s) as u8,
                    se: (3.0 * s) as u8,
                },
                Color32::from_black_alpha(185),
            );
            let (tag_txt, tag_col) = if price > 0 {
                (compact_slot_price(price), money_color(price))
            } else {
                (xlqy_core::tr!("未标价").to_string(), CRIMSON_ACCENT)
            };
            ui.painter().text(
                tag_rect.center(),
                Align2::CENTER_CENTER,
                &tag_txt,
                glass::font(frame, 7.2),
                tag_col,
            );
            if let Some((tier, flags)) = stall_aura {
                crate::screen_ui::slot_aura::paint_slot_aura_front(
                    ui, rect, cell_cr_px, s, tier, flags,
                );
            }
        }

        if is_hovered {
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
            parent,
            UiNodeKind::Button,
            source,
            Vec::new(),
            Some("typed_ui_event"),
        );
    }
    hovered
}

/// The hint of the item under the mouse, over everything else.
pub(super) fn paint_hint(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    parent: &str,
    hovered: Option<Hint>,
) {
    if let Some((anchor, tooltip)) = hovered {
        inventory::paint_item_tooltip(ui, frame, anchor, &tooltip, "vending", parent);
    }
}
