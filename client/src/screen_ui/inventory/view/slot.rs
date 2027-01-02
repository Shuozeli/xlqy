//! One bag or equipment slot, and the text button of the bag window.

use super::*;

pub(super) fn pointer_in(ui: &egui::Ui, response: &egui::Response, rect: Rect) -> bool {
    crate::screen_ui::inventory::item_hovered(ui, response, rect)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn text_button(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    src: SourceRect,
    label: &str,
    font_size: f32,
    primary_gold: bool,
    active: bool,
    enabled: bool,
    hover_title: &str,
    hover_detail: &str,
    hover_out: &mut Option<HoverCard>,
) -> bool {
    let s = frame.plane.scale;
    let rect = frame.rect(src.0, src.1, src.2, src.3);
    let resp = frame.interact(ui, id, rect);
    let hovered = pointer_in(ui, &resp, rect);
    let radius = (3.0 * s).min(rect.height() * 0.35);

    let (bg, edge, fg) = if !enabled {
        (JADE_WELL, BRONZE_SOFT, FAINT_JADE)
    } else if primary_gold {
        (
            if hovered { GOLD_CTA_HOVER } else { GOLD_CTA_BG },
            GOLD_BRIGHT,
            Color32::from_rgb(20, 14, 6),
        )
    } else if active {
        (JADE_TAB_ACTIVE, GOLD_BRIGHT, GOLD_BRIGHT)
    } else if hovered {
        (JADE_BTN_HOVER, GOLD_BRIGHT, GOLD_BRIGHT)
    } else {
        (JADE_BTN, BRONZE_EDGE, IVORY_INK)
    };

    ui.painter().rect_filled(rect, radius, bg);
    ui.painter().rect_stroke(
        rect,
        radius,
        Stroke::new(
            if primary_gold || active || hovered {
                1.1
            } else {
                0.8
            },
            edge,
        ),
        StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        glass::font(frame, font_size),
        fg,
    );

    frame.record(
        id,
        PARENT,
        UiNodeKind::Button,
        src,
        vec![glass::text_trace(label, id, font_size, fg)],
        Some(if enabled { "typed_ui_event" } else { "disabled" }),
    );
    if hovered && !hover_title.is_empty() {
        *hover_out = Some(HoverCard::simple(src, hover_title, hover_detail));
    }
    enabled && resp.clicked()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn native_slot(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    source: (f32, f32, f32, f32),
    value: Option<&xlqy_core::ItemView>,
    slot: SlotRef,
    world: &xlqy_core::WorldSnapshot,
    occupant: Option<xlqy_core::ItemRef>,
    shop_service: Option<&xlqy_core::ShopServiceContext>,
    transparent_empty: bool,
) -> Option<((f32, f32, f32, f32), xlqy_core::ItemTooltip)> {
    let s = frame.plane.scale;
    let rect = frame.rect(source.0, source.1, source.2, source.3);
    let response = frame.interact(ui, id, rect);
    let hovered = pointer_in(ui, &response, rect);

    let cr_px = 2.5 * s;
    let cr = CornerRadius::same(cr_px as u8);
    let slot_aura = value.map(crate::screen_ui::slot_aura::classify_item_view);
    if !transparent_empty && value.is_some() {
        // Subtle backing only when an item sits in the cell; keeps panel-inventory artwork clean.
        if let Some((tier, flags)) = slot_aura {
            crate::screen_ui::slot_aura::paint_slot_aura_back(
                ui, rect, cr_px, s, tier, flags,
            );
        }
    } else if let Some((tier, flags)) = slot_aura {
        crate::screen_ui::slot_aura::paint_slot_aura_back(
            ui, rect, cr_px, s, tier, flags,
        );
    }
    if hovered {
        ui.painter().rect_stroke(
            rect,
            cr,
            Stroke::new(1.3, GOLD_BRIGHT),
            StrokeKind::Inside,
        );
    } else if let Some(val) = value.filter(|it| item::is_gear_piece(it)) {
        let tier = val.item_class.clamp(0, 4) as u8;
        ui.painter().rect_stroke(
            rect,
            cr,
            Stroke::new(0.9, item::tier_border_color(tier)),
            StrokeKind::Inside,
        );
    }

    let inner = rect.shrink(0.5 * s);
    let painted_item =
        value.and_then(|value| item::paint_with_world(ui, frame.plane, inner, value, Some(world)));
    if let Some((tier, flags)) = slot_aura {
        crate::screen_ui::slot_aura::paint_slot_aura_front(
            ui, rect, cr_px, s, tier, flags,
        );
    }

    if response.clicked() {
        let accepted_context = shop_service.filter(|context| {
            matches!(slot, SlotRef::Bag(_))
                || (context.service == xlqy_core::ShopItemService::Repair
                    && matches!(slot, SlotRef::Equip(_)))
        });
        if let Some(context) = accepted_context.filter(|_| occupant.is_some()) {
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
        if shop_service.is_some() {
            frame.events.push(UiEvent::SetShopService(None));
        } else if let Some(occupant) = occupant {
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
        PARENT,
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
