use bevy_egui::egui::{self, Align2, CornerRadius, Stroke};
use xlqy_core::equipment_workshop::{
    EquipmentWorkshopUiEvent, WorkshopItemRow, WorkshopSource, WorkshopView,
};
use xlqy_core::{ItemTooltip, UiEvent, WorldSnapshot};
use xlqy_testkit::UiNodeKind;

use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, Segment, SourceRect};

use super::{class_color, draw_icon, WINDOW};

const ROW_H: f32 = 44.0;

pub(super) fn draw(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: &WorldSnapshot,
    view: &WorkshopView,
    src: SourceRect,
) -> Option<(SourceRect, ItemTooltip)> {
    let s = frame.plane.scale;
    let seg_src: SourceRect = (src.0, src.1, src.2, 24.0);
    let eq_label = xlqy_core::tr!("已穿戴({})", view.equipped_items.len());
    let bag_label = xlqy_core::tr!("背包({})", view.bag_items.len());
    let segments = vec![
        Segment {
            id: "workshop.source.equipped".into(),
            label: &eq_label,
            selected: view.source == WorkshopSource::Equipped,
            event: UiEvent::EquipmentWorkshop(EquipmentWorkshopUiEvent::SelectSource(
                WorkshopSource::Equipped,
            )),
        },
        Segment {
            id: "workshop.source.bag".into(),
            label: &bag_label,
            selected: view.source == WorkshopSource::Bag,
            event: UiEvent::EquipmentWorkshop(EquipmentWorkshopUiEvent::SelectSource(
                WorkshopSource::Bag,
            )),
        },
    ];
    glass::segmented(ui, frame, (WINDOW, "workshop.source"), seg_src, segments);

    let list_src: SourceRect = (src.0, src.1 + 30.0, src.2, src.3 - 30.0);
    let list_rect = frame.rect(list_src.0, list_src.1, list_src.2, list_src.3);
    let rows = match view.source {
        WorkshopSource::Equipped => &view.equipped_items,
        WorkshopSource::Bag => &view.bag_items,
    };

    if rows.is_empty() {
        fx::paint_ios_card(ui.painter(), list_rect, 10.0 * s, false);
        glass::text(
            ui,
            frame,
            list_src,
            (xlqy_core::tr!("暂无可打造的装备"), 10.0, theme::LABEL_3),
            Align2::CENTER_CENTER,
        );
        return None;
    }

    let mut hovered_tooltip = None;
    ui.scope_builder(egui::UiBuilder::new().max_rect(list_rect), |ui| {
        ui.style_mut().spacing.scroll = egui::style::ScrollStyle::thin();
        egui::ScrollArea::vertical()
            .id_salt("workshop-item-selector")
            .max_height(list_rect.height())
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0 * s;
                let width = ui.available_width() - 4.0 * s;
                for (idx, row) in rows.iter().enumerate() {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(width, ROW_H * s), egui::Sense::hover());
                    if let Some(tip) = draw_row(ui, frame, world, row, idx, rect) {
                        hovered_tooltip = Some(tip);
                    }
                }
            });
    });
    hovered_tooltip
}

fn draw_row(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: &WorldSnapshot,
    row: &WorkshopItemRow,
    idx: usize,
    rect: egui::Rect,
) -> Option<(SourceRect, ItemTooltip)> {
    let s = frame.plane.scale;
    let src = frame.plane.source_rect(rect);
    let id = format!("workshop.item.{idx}");
    // egui rounds the row to whole pixels: allow it one pixel over the edge.
    let visible = ui.clip_rect().expand(1.0).contains_rect(rect);
    let hovered = visible
        && ui.input(|i| i.pointer.hover_pos().is_some_and(|p| rect.contains(p)));

    let (fill, edge) = if row.selected {
        (theme::IOS_BLUE_SOFT, theme::IOS_BLUE)
    } else if hovered {
        (theme::CARD_HOVER, theme::CARD_EDGE)
    } else {
        (theme::CARD_BG, theme::CARD_EDGE)
    };
    fx::paint_glass_surface(
        ui.painter(),
        rect,
        8.0 * s,
        fill,
        edge,
        if row.selected { theme::CARD_SPECULAR } else { egui::Color32::TRANSPARENT },
        if row.selected { 1.2 } else { 0.8 },
    );

    // Rarity stripe on left edge
    let stripe = egui::Rect::from_min_size(
        egui::pos2(rect.left() + 3.0 * s, rect.top() + 7.0 * s),
        egui::vec2(3.0 * s, rect.height() - 14.0 * s),
    );
    ui.painter()
        .rect_filled(stripe, CornerRadius::same((2.0 * s) as u8), class_color(row.item_class));

    // Item icon
    let icon_rect = frame.rect(src.0 + 10.0, src.1 + 7.0, 30.0, 30.0);
    ui.painter()
        .rect_filled(icon_rect, CornerRadius::same((5.0 * s) as u8), theme::WELL_BG);
    draw_icon(ui, &row.icon, icon_rect);

    let ink = class_color(row.item_class);
    glass::text(
        ui,
        frame,
        (src.0 + 46.0, src.1 + 5.0, src.2 - 84.0, 16.0),
        (&row.name, 10.5, ink),
        Align2::LEFT_CENTER,
    );
    let sub = xlqy_core::tr!("{}级 · {}", row.required_level, row.slot_tag);
    glass::text(
        ui,
        frame,
        (src.0 + 46.0, src.1 + 22.0, src.2 - 54.0, 15.0),
        (&sub, 8.8, theme::LABEL_2),
        Align2::LEFT_CENTER,
    );
    if row.star > 0 {
        let star_text = format!("{}★", row.star);
        glass::text(
            ui,
            frame,
            (src.0 + src.2 - 36.0, src.1 + 5.0, 30.0, 16.0),
            (&star_text, 9.5, theme::IOS_ORANGE),
            Align2::RIGHT_CENTER,
        );
    }

    if visible {
        let resp = frame.interact(ui, &id, rect);
        if resp.clicked() {
            frame.events.push(UiEvent::EquipmentWorkshop(
                EquipmentWorkshopUiEvent::SelectItem(row.slot),
            ));
        }
        frame.record(
            &id,
            WINDOW,
            UiNodeKind::Button,
            src,
            vec![glass::text_trace(&row.name, "workshop.item.name", 10.5, ink)],
            Some("typed_ui_event"),
        );
    } else {
        let _ = Stroke::NONE;
    }

    if hovered {
        let tip_slot = if row.selected {
            xlqy_core::SlotRef::LifeSkill(0)
        } else {
            row.slot
        };
        xlqy_core::item_tooltip(world, tip_slot).map(|tip| (src, tip))
    } else {
        None
    }
}
