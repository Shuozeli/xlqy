//! Right-click menu of an item in a bag or equipment slot.

use super::*;

/// Classical dark-jade & burnished-bronze context menu for native bag / equip slots.
///
/// Shares the exact opaque backing, width, row height, border, and hover style
/// of `v3_menu` via `context_menu`. For non-pet equippable native bag items,
/// hides dead rows (`使用` / `命名` / `拆分`) and aligns the top actions with V3
/// equipment (`装备 / 去工坊强化 / 摆摊 / 回收 / 认主 / 出售 / 销毁 / 展示`).
pub fn draw_item_menu_with_v3(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    menu: &xlqy_core::ItemMenuView,
    world: Option<&xlqy_core::WorldSnapshot>,
    mut v3: Option<&mut V3HudState>,
) {
    use crate::screen_ui::v3_panels::WorkshopTarget;
    enum DeepLink {
        Equip(WorkshopTarget),
        PetMount(WorkshopTarget),
        Tab(u8),
        Gacha,
        SecretRealm,
    }
    enum EntryAction {
        Activate(u8),
        DeepLink(DeepLink),
        OpenVending,
        RecycleBagSlot(u16),
    }
    struct MenuEntry {
        id: String,
        label: &'static str,
        accent: bool,
        action: EntryAction,
    }

    let bag_inst = match menu.slot {
        SlotRef::Bag(idx) => world.and_then(|w| w.bag.iter().find(|it| it.i == i64::from(idx))),
        _ => None,
    };
    let is_pet_or_mount = bag_inst.is_some_and(|it| {
        it.equip_slot == 8 || it.equip_slot == 9 || it.pet_level > 0 || !it.pet_name.is_empty()
    });
    let is_native_non_pet_equip = bag_inst.is_some_and(|it| it.equippable && !is_pet_or_mount);

    let deep_link: Option<(&'static str, DeepLink)> = if v3.is_some() {
        match menu.slot {
            SlotRef::Equip(eq_slot) => {
                let idx = eq_slot.to_idx() as usize;
                if idx == 8 || idx == 9 {
                    Some((
                        xlqy_core::tr!("去工坊养成"),
                        DeepLink::PetMount(WorkshopTarget::Equip(idx)),
                    ))
                } else {
                    Some((
                        xlqy_core::tr!("去工坊强化"),
                        DeepLink::Equip(WorkshopTarget::Equip(idx)),
                    ))
                }
            }
            SlotRef::Bag(idx) => {
                if let Some(it) = bag_inst {
                    if is_pet_or_mount {
                        Some((
                            xlqy_core::tr!("去工坊养成"),
                            DeepLink::PetMount(WorkshopTarget::Bag(idx as usize)),
                        ))
                    } else if it.equippable {
                        Some((
                            xlqy_core::tr!("去工坊强化"),
                            DeepLink::Equip(WorkshopTarget::Bag(idx as usize)),
                        ))
                    } else if it.name.contains("兽魂石")
                        || it.name.contains("灵泉露")
                        || it.name.contains("坐骑灵羽")
                    {
                        Some((xlqy_core::tr!("去工坊养成"), DeepLink::Tab(4)))
                    } else if it.name.contains("强化宝石") || it.name.contains("宝石") {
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

    let mut entries: Vec<MenuEntry> = Vec::with_capacity(menu.rows.len() + 3);
    if is_native_non_pet_equip {
        // Non-pet equippable native bag item: hide dead 使用(0)/命名(2)/拆分(4)
        // rows and mirror V3Equip's top order (装备 / 去工坊强化 / 摆摊 / 回收).
        if let Some(equip_row) = menu.rows.iter().find(|r| r.index == 1) {
            entries.push(MenuEntry {
                id: format!("inventory.item-menu.action.{}", equip_row.index),
                label: equip_row.label,
                accent: false,
                action: EntryAction::Activate(equip_row.index),
            });
        }
        if let Some((label, link)) = deep_link {
            entries.push(MenuEntry {
                id: "inventory.item-menu.workshop".into(),
                label,
                accent: true,
                action: EntryAction::DeepLink(link),
            });
        }
        entries.push(MenuEntry {
            id: "inventory.item-menu.stall".into(),
            label: xlqy_core::tr!("摆摊"),
            accent: false,
            action: EntryAction::OpenVending,
        });
        if let SlotRef::Bag(idx) = menu.slot {
            entries.push(MenuEntry {
                id: "inventory.item-menu.recycle".into(),
                label: xlqy_core::tr!("回收"),
                accent: false,
                action: EntryAction::RecycleBagSlot(idx as u16),
            });
        }
        for row in &menu.rows {
            if matches!(row.index, 0 | 1 | 2 | 4) {
                continue;
            }
            entries.push(MenuEntry {
                id: format!("inventory.item-menu.action.{}", row.index),
                label: row.label,
                accent: false,
                action: EntryAction::Activate(row.index),
            });
        }
    } else {
        for row in &menu.rows {
            entries.push(MenuEntry {
                id: format!("inventory.item-menu.action.{}", row.index),
                label: row.label,
                accent: false,
                action: EntryAction::Activate(row.index),
            });
        }
        if let Some((label, link)) = deep_link {
            entries.push(MenuEntry {
                id: "inventory.item-menu.workshop".into(),
                label,
                accent: true,
                action: EntryAction::DeepLink(link),
            });
        }
    }

    let source = context_menu::menu_source(menu.x, menu.y, entries.len());
    frame.interactive_rects.push(frame.plane.rect);
    let rect = context_menu::paint_menu_panel(
        ui,
        frame,
        source,
        "inventory.item-menu",
        "modal_item_menu",
    );

    for (position, entry) in entries.into_iter().enumerate() {
        let response = context_menu::paint_menu_row(
            ui,
            frame,
            source,
            position,
            &entry.id,
            "inventory.item-menu",
            entry.label,
            entry.accent,
            true,
        );
        if response.clicked() {
            match entry.action {
                EntryAction::Activate(index) => {
                    frame.events.push(UiEvent::ActivateItemMenu(index));
                }
                EntryAction::DeepLink(link) => {
                    if let Some(v3_state) = v3.as_deref_mut() {
                        match link {
                            DeepLink::Equip(t) => v3_state.open_workshop_equip(t),
                            DeepLink::PetMount(t) => v3_state.open_workshop_pet_mount(t),
                            DeepLink::Tab(tab) => v3_state.open_workshop(tab),
                            DeepLink::Gacha => v3_state.open_gacha(),
                            DeepLink::SecretRealm => v3_state.open_secret_realm(),
                        }
                    }
                    frame.events.push(UiEvent::CloseItemMenu);
                }
                EntryAction::OpenVending => {
                    frame.events.push(UiEvent::OpenWindow(WindowId::VendingSeller));
                    frame.events.push(UiEvent::CloseItemMenu);
                }
                EntryAction::RecycleBagSlot(slot) => {
                    frame
                        .events
                        .push(UiEvent::V3Action(V3ActionRequest::RecycleBagSlot(slot)));
                    frame.events.push(UiEvent::CloseItemMenu);
                }
            }
        }
    }

    if context_menu::should_dismiss(ui, rect) {
        frame.events.push(UiEvent::CloseItemMenu);
    }
}
