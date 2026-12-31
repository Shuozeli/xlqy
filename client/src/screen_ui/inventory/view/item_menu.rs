//! Right-click menu of an item in a bag or equipment slot.

use super::*;

/// Classical dark-jade & burnished-bronze context menu for native bag / equip slots.
pub fn draw_item_menu_with_v3(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    menu: &xlqy_core::ItemMenuView,
    world: Option<&xlqy_core::WorldSnapshot>,
    v3: Option<&mut V3HudState>,
) {
    use crate::screen_ui::v3_panels::WorkshopTarget;
    enum DeepLink {
        Equip(WorkshopTarget),
        PetMount(WorkshopTarget),
        Tab(u8),
        Gacha,
        SecretRealm,
    }
    let deep_link: Option<(&'static str, DeepLink)> = if v3.is_some() {
        match menu.slot {
            SlotRef::Equip(eq_slot) => {
                let idx = eq_slot.to_idx() as usize;
                if idx == 8 || idx == 9 {
                    Some((xlqy_core::tr!("去工坊养成"), DeepLink::PetMount(WorkshopTarget::Equip(idx))))
                } else {
                    Some((xlqy_core::tr!("去工坊强化"), DeepLink::Equip(WorkshopTarget::Equip(idx))))
                }
            }
            SlotRef::Bag(idx) => {
                let inst = world.and_then(|w| w.bag.iter().find(|it| it.i == i64::from(idx)));
                if let Some(it) = inst {
                    if it.equip_slot == 8 || it.equip_slot == 9 || it.pet_level > 0 || !it.pet_name.is_empty() {
                        Some((xlqy_core::tr!("去工坊养成"), DeepLink::PetMount(WorkshopTarget::Bag(idx as usize))))
                    } else if it.equippable {
                        Some((xlqy_core::tr!("去工坊强化"), DeepLink::Equip(WorkshopTarget::Bag(idx as usize))))
                    } else if it.name.contains("兽魂石")
                        || it.name.contains("灵泉露")
                        || it.name.contains("坐骑灵羽")
                    {
                        Some((xlqy_core::tr!("去工坊养成"), DeepLink::Tab(4)))
                    } else if it.name.contains("强化宝石")
                        || it.name.contains("宝石")
                    {
                        Some((xlqy_core::tr!("去工坊强化"), DeepLink::Tab(3)))
                    } else if it.name.contains("矿")
                        || it.name.contains("草")
                        || it.name.contains("木")
                        || it.name.contains("皮")
                        || it.name.contains("骨")
                    {
                        Some((xlqy_core::tr!("去工坊炼丹"), DeepLink::Tab(1)))
                    } else if it.name == "天兽令" {
                        Some((xlqy_core::tr!("去仙坛"), DeepLink::Gacha))
                    } else if it.name == "秘境卷轴" {
                        Some((xlqy_core::tr!("去秘境"), DeepLink::SecretRealm))
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            _ => None,
        }
    } else {
        None
    };

    const WIDTH: f32 = 76.0;
    const ROW_X: f32 = 4.0;
    const ROW_Y: f32 = 4.0;
    const ROW_WIDTH: f32 = 68.0;
    const ROW_HEIGHT: f32 = 22.0;
    let total_rows = menu.rows.len() + usize::from(deep_link.is_some());
    let height = (total_rows.max(1) as f32 * ROW_HEIGHT + 8.0).max(32.0);
    let s = frame.plane.scale;
    // The longest menu, with its workshop row, still ends on the screen.
    let top = menu.y.min(596.0 - height);
    let source = (menu.x, top, WIDTH, height);
    let rect = frame.rect(source.0, source.1, source.2, source.3);
    frame.interactive_rects.push(frame.plane.rect);
    fx::paint_drop_shadow(ui.painter(), rect, 5.0 * s, 5.0 * s);
    ui.painter().rect_filled(
        rect,
        5.0 * s,
        Color32::from_rgba_premultiplied(12, 22, 26, 242),
    );
    ui.painter().rect_stroke(
        rect,
        5.0 * s,
        Stroke::new(1.1 * s, BRONZE_EDGE),
        StrokeKind::Inside,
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
            top + ROW_Y + position as f32 * ROW_HEIGHT,
            ROW_WIDTH,
            ROW_HEIGHT,
        );
        let physical = frame.rect(row_source.0, row_source.1, row_source.2, row_source.3);
        let response = frame.interact(
            ui,
            &format!("inventory.item-menu.action.{}", row.index),
            physical,
        );
        if response.hovered() {
            ui.painter().rect_filled(
                physical,
                CornerRadius::same((3.0 * s) as u8),
                JADE_BTN_HOVER,
            );
        }
        let color = if response.hovered() { GOLD } else { IVORY_INK };
        ui.painter().text(
            physical.center(),
            Align2::CENTER_CENTER,
            row.label,
            glass::font(frame, 10.2),
            color,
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
                font_size_centi: 1020,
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
    if let (Some((label, action)), Some(v3_state)) = (deep_link, v3) {
        let row_idx = menu.rows.len();
        let row_source = (
            menu.x + ROW_X,
            top + ROW_Y + row_idx as f32 * ROW_HEIGHT,
            ROW_WIDTH,
            ROW_HEIGHT,
        );
        let physical = frame.rect(row_source.0, row_source.1, row_source.2, row_source.3);
        let id = "inventory.item-menu.workshop";
        let response = frame.interact(ui, id, physical);
        if response.hovered() {
            ui.painter().rect_filled(
                physical,
                CornerRadius::same((3.0 * s) as u8),
                JADE_BTN_HOVER,
            );
        }
        let color = if response.hovered() { GOLD_BRIGHT } else { CYAN_ENCHANT };
        ui.painter().text(
            physical.center(),
            Align2::CENTER_CENTER,
            label,
            glass::font(frame, 9.8),
            color,
        );
        if response.clicked() {
            match action {
                DeepLink::Equip(t) => v3_state.open_workshop_equip(t),
                DeepLink::PetMount(t) => v3_state.open_workshop_pet_mount(t),
                DeepLink::Tab(tab) => v3_state.open_workshop(tab),
                DeepLink::Gacha => v3_state.open_gacha(),
                DeepLink::SecretRealm => v3_state.open_secret_realm(),
            }
            frame.events.push(UiEvent::CloseItemMenu);
        }
        frame.record(
            id,
            "inventory.item-menu",
            UiNodeKind::Button,
            row_source,
            vec![glass::text_trace(label, id, 9.8, color)],
            Some("typed_ui_event"),
        );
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
