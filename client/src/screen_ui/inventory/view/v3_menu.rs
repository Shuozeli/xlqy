//! Right-click menu of a 3.0 bag entry.

use std::borrow::Cow;

use super::*;

/// Right-click context menu for V3 equipment (`装备 / 去工坊附魔 / 摆摊 / 回收 / 展示`)
/// and V3 stack items (`使用` or `出战` / workshop deep-link / `摆摊`).
pub fn draw_v3_bag_menu(
    context: &egui::Context,
    _world: &xlqy_core::WorldSnapshot,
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
    }

    // (label, accent, action)
    let mut rows: Vec<(Cow<'static, str>, bool, Action)> = Vec::new();
    match &menu.target {
        V3BagMenuTarget::V3Equip { item_uid, name } => {
            rows.push((xlqy_core::tr!("装备").into(), false, Action::Wear(*item_uid)));
            rows.push((
                xlqy_core::tr!("去工坊附魔").into(),
                true,
                Action::WorkshopEquipEnchant(*item_uid),
            ));
            rows.push((xlqy_core::tr!("摆摊").into(), false, Action::StallEquip(*item_uid)));
            rows.push((xlqy_core::tr!("回收").into(), false, Action::Recycle(*item_uid)));
            rows.push((
                xlqy_core::tr!("展示").into(),
                false,
                Action::Show(*item_uid, name.clone()),
            ));
        }
        V3BagMenuTarget::V3Stack {
            item_uid,
            name,
            category,
        } => {
            if name == "秘境卷轴" {
                rows.push((xlqy_core::tr!("使用").into(), false, Action::OpenSecretRealm));
            } else if name == "天兽令" {
                rows.push((xlqy_core::tr!("使用").into(), false, Action::OpenGacha));
            } else if *category == V3ItemCategory::PetsMounts {
                rows.push((xlqy_core::tr!("出战").into(), false, Action::SummonPet(*item_uid)));
                rows.push((
                    xlqy_core::tr!("去工坊养成").into(),
                    true,
                    Action::OpenWorkshop(4),
                ));
            } else if *category == V3ItemCategory::Materials {
                rows.push((
                    xlqy_core::tr!("去工坊提纯").into(),
                    true,
                    Action::OpenWorkshop(0),
                ));
                rows.push((
                    xlqy_core::tr!("去工坊炼丹").into(),
                    true,
                    Action::OpenWorkshop(1),
                ));
            } else if *category == V3ItemCategory::GemsTalismans {
                let tab = if name.contains("兽魂")
                    || name.contains("灵泉")
                    || name.contains("灵羽")
                {
                    4
                } else {
                    3
                };
                rows.push((
                    xlqy_core::tr!("去工坊使用").into(),
                    true,
                    Action::OpenWorkshop(tab),
                ));
            }
            rows.push((xlqy_core::tr!("摆摊").into(), false, Action::StallStack(name.clone())));
        }
    }

    let source = context_menu::menu_source(menu.x, menu.y, rows.len());
    let mut frame = ScreenFrame::new(plane, interactive_rects, events, trace);
    let mut close_menu = false;
    let mut trigger_secret = false;
    let mut trigger_gacha = false;
    let mut open_workshop_tab: Option<u8> = None;
    let mut open_workshop_v3_equip: Option<u64> = None;

    egui::Area::new("xlqy.screen.inventory.v3-bag-menu".into())
        .order(egui::Order::Tooltip)
        .fade_in(false)
        .fixed_pos(context.viewport_rect().min)
        .show(context, |ui| {
            ui.set_min_size(context.viewport_rect().size());
            let rect = context_menu::paint_menu_panel(
                ui,
                &mut frame,
                source,
                "inventory.v3-menu",
                "v3_bag_context_menu",
            );
            frame.interactive_rects.push(rect);
            for (idx, (label, accent, action)) in rows.into_iter().enumerate() {
                let id = format!("inventory.v3-menu.action.{idx}");
                let resp = context_menu::paint_menu_row(
                    ui,
                    &mut frame,
                    source,
                    idx,
                    &id,
                    "inventory.v3-menu",
                    &label,
                    accent,
                    true,
                );
                if resp.clicked() {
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
            if context_menu::should_dismiss(ui, rect) {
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
