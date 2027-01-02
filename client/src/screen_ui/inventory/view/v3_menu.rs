//! Right-click menu of a 3.0 bag entry.

use std::borrow::Cow;

use super::*;

/// Right-click context menu for V3 equipment (`穿戴 / 附魔 / 摆摊 / 回收`) and
/// V3 stack items (`使用` or `出战` / `摆摊`). What is put on goes by way of
/// the ordinary bag, so `穿戴` and `出战` stand over how full that one is: the
/// grid shows both bags, and free cells after its 1000 places take nothing.
pub fn draw_v3_bag_menu(
    context: &egui::Context,
    world: &xlqy_core::WorldSnapshot,
    plane: SourcePlane,
    v3: &mut V3HudState,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<UiEvent>,
    trace: &mut UiRenderTree,
) {
    let Some(menu) = v3.v3_bag_menu.clone() else {
        return;
    };
    enum Action {
        Wear(u64),
        WorkshopEquipEnchant(u64),
        StallEquip(u64),
        Recycle(u64),
        Show(u64, String),
        OpenSecretRealm,
        OpenGacha,
        SummonPet(u64),
        OpenWorkshop(u8),
        StallStack(String),
        /// A line to read.
        Read,
    }

    let mut rows: Vec<(Cow<'static, str>, bool, Action)> = Vec::new();
    match &menu.target {
        V3BagMenuTarget::V3Equip { item_uid, name } => {
            rows.push((xlqy_core::tr!("穿戴").into(), true, Action::Wear(*item_uid)));
            rows.push((xlqy_core::tr!("去工坊附魔").into(), true, Action::WorkshopEquipEnchant(*item_uid)));
            rows.push((xlqy_core::tr!("摆摊").into(), true, Action::StallEquip(*item_uid)));
            rows.push((xlqy_core::tr!("回收").into(), true, Action::Recycle(*item_uid)));
            rows.push((xlqy_core::tr!("展示").into(), true, Action::Show(*item_uid, name.clone())));
        }
        V3BagMenuTarget::V3Stack {
            item_uid,
            name,
            category,
        } => {
            if name == "秘境卷轴" {
                rows.push((xlqy_core::tr!("使用").into(), true, Action::OpenSecretRealm));
            } else if name == "天兽令" {
                rows.push((xlqy_core::tr!("使用").into(), true, Action::OpenGacha));
            } else if *category == V3ItemCategory::PetsMounts {
                rows.push((xlqy_core::tr!("出战").into(), true, Action::SummonPet(*item_uid)));
                rows.push((xlqy_core::tr!("去工坊养成").into(), true, Action::OpenWorkshop(4)));
            } else if *category == V3ItemCategory::Materials {
                rows.push((xlqy_core::tr!("去工坊提纯").into(), true, Action::OpenWorkshop(0)));
                rows.push((xlqy_core::tr!("去工坊炼丹").into(), true, Action::OpenWorkshop(1)));
            } else if *category == V3ItemCategory::GemsTalismans {
                let tab = if name.contains("兽魂")
                    || name.contains("灵泉")
                    || name.contains("灵羽")
                {
                    4
                } else {
                    3
                };
                rows.push((xlqy_core::tr!("去工坊使用").into(), true, Action::OpenWorkshop(tab)));
            }
            rows.push((xlqy_core::tr!("摆摊").into(), true, Action::StallStack(name.clone())));
        }
    }
    if rows.iter().any(|(_, _, action)| matches!(action, Action::Wear(_) | Action::SummonPet(_))) {
        let used = world.bag.len();
        rows.push((xlqy_core::tr!("普通背包 {}/{}", used, NATIVE_BAG_SLOTS).into(), false, Action::Read));
    }

    const WIDTH: f32 = 98.0;
    const ROW_X: f32 = 4.0;
    const ROW_Y: f32 = 4.0;
    const ROW_W: f32 = 90.0;
    const ROW_H: f32 = 22.0;
    let height = (rows.len().max(1) as f32 * ROW_H + 8.0).max(30.0);
    let source = (menu.x.clamp(4.0, 796.0 - WIDTH), menu.y.clamp(18.0, 592.0 - height), WIDTH, height);
    let mut frame = ScreenFrame::new(plane, interactive_rects, events, trace);
    let mut close_menu = false;
    let mut trigger_secret = false;
    let mut trigger_gacha = false;
    let mut open_workshop_tab: Option<u8> = None;
    let mut open_workshop_v3_equip: Option<u64> = None;

    egui::Area::new("xlqy.screen.inventory.v3-bag-menu".into())
        .order(egui::Order::Tooltip)
        .fixed_pos(context.viewport_rect().min)
        .show(context, |ui| {
            ui.set_min_size(context.viewport_rect().size());
            let s = frame.plane.scale;
            let rect = frame.rect(source.0, source.1, source.2, source.3);
            frame.interactive_rects.push(rect);
            fx::paint_drop_shadow(ui.painter(), rect, 4.0 * s, 4.0 * s);
            ui.painter().rect_filled(
                rect,
                4.0 * s,
                Color32::from_rgba_premultiplied(12, 22, 26, 244),
            );
            ui.painter().rect_stroke(
                rect,
                4.0 * s,
                Stroke::new(1.0 * s, BRONZE_EDGE),
                StrokeKind::Inside,
            );
            frame.record(
                "inventory.v3-menu",
                "ui.screen-tree",
                UiNodeKind::Panel,
                source,
                Vec::new(),
                Some("v3_bag_context_menu"),
            );
            for (idx, (label, enabled, action)) in rows.into_iter().enumerate() {
                let row_src = (
                    source.0 + ROW_X,
                    source.1 + ROW_Y + idx as f32 * ROW_H,
                    ROW_W,
                    ROW_H,
                );
                let phys = frame.rect(row_src.0, row_src.1, row_src.2, row_src.3);
                let id = format!("inventory.v3-menu.action.{idx}");
                let resp = frame.interact(ui, &id, phys);
                if enabled && resp.hovered() {
                    ui.painter().rect_filled(
                        phys,
                        CornerRadius::same((3.0 * s) as u8),
                        JADE_BTN_HOVER,
                    );
                }
                let full = matches!(action, Action::Read) && world.bag.len() >= NATIVE_BAG_SLOTS;
                let color = if full {
                    FULL_BAG
                } else if !enabled {
                    MUTED_JADE
                } else if resp.hovered() {
                    GOLD_BRIGHT
                } else {
                    IVORY_INK
                };
                ui.painter().text(
                    phys.center(),
                    Align2::CENTER_CENTER,
                    &label,
                    glass::font(&frame, 9.8),
                    color,
                );
                frame.record(
                    &id,
                    "inventory.v3-menu",
                    UiNodeKind::Button,
                    row_src,
                    vec![glass::text_trace(&label, &id, 9.8, color)],
                    Some(if enabled { "typed_ui_event" } else { "disabled" }),
                );
                if enabled && resp.clicked() {
                    match action {
                        Action::Wear(uid) => frame
                            .events
                            .push(UiEvent::V3Action(V3ActionRequest::WearEquipment(uid))),
                        Action::WorkshopEquipEnchant(uid) => open_workshop_v3_equip = Some(uid),
                        Action::StallEquip(uid) => {
                            frame.events.push(UiEvent::OpenWindow(WindowId::VendingSeller));
                            frame
                                .events
                                .push(UiEvent::V3Action(V3ActionRequest::ListEquipToStall(uid)));
                        }
                        Action::Recycle(uid) => frame
                            .events
                            .push(UiEvent::V3Action(V3ActionRequest::RecycleSingleEquip(uid))),
                        Action::Show(uid, name) => frame
                            .events
                            .push(UiEvent::ChatShow { place: format!("piece:{uid}"), name }),
                        Action::Read => {}
                        Action::OpenSecretRealm => trigger_secret = true,
                        Action::OpenGacha => trigger_gacha = true,
                        Action::OpenWorkshop(tab) => open_workshop_tab = Some(tab),
                        Action::SummonPet(uid) => frame
                            .events
                            .push(UiEvent::V3Action(V3ActionRequest::SummonV3Pet(uid))),
                        Action::StallStack(name) => {
                            frame.events.push(UiEvent::OpenWindow(WindowId::VendingSeller));
                            frame.events.push(UiEvent::V3Action(
                                V3ActionRequest::ListStackToStall {
                                    item_name: name,
                                    quantity: 0,
                                },
                            ));
                        }
                    }
                    close_menu = true;
                }
            }
            let clicked_outside = ui.input(|i| {
                i.pointer.any_click()
                    && i.pointer
                        .latest_pos()
                        .is_some_and(|pos| !rect.contains(pos))
            });
            if clicked_outside || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                close_menu = true;
            }
        });

    if close_menu {
        v3.v3_bag_menu = None;
    }
    if trigger_secret {
        v3.open_secret_realm();
    }
    if trigger_gacha {
        v3.open_gacha();
    }
    if let Some(uid) = open_workshop_v3_equip {
        v3.open_workshop_equip(crate::screen_ui::v3_panels::WorkshopTarget::V3Equip(uid));
    }
    if let Some(tab) = open_workshop_tab {
        v3.open_workshop(tab);
    }
}
