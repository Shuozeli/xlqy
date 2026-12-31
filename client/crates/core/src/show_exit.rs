//! Source `KmGame::ShowExit` (GameClient GameMain.cpp:2726-2758): what an
//! in-game Esc does once no modal, carried item or picked skill owns it.
//!
//! In order:
//! 1. `CancelCont` ends a 特色动作 (`m_AppeAct`). The remake has no 特色动作
//!    (no emotes, user decision 2026-11-22), so there is nothing to cancel.
//! 2. A selected target is cleared while the hero stands; otherwise the
//!    system log reads 「只有在站立状态下才能取消目标」.
//! 3. Any window or fly-out beyond the always-shown HUD (status bar, menu,
//!    chat; the system log and the small map are not counted) triggers
//!    `CloseAllWindow` (GameMain.cpp:2393-2415), which keeps the small map.
//!    The remake's world-state service windows (欧冶子 upgrade/洗练, 镶嵌,
//!    装备回收, the inspected guild) are UI nodes of that list too, so
//!    [`world_windows`] closes them in the same step.
//! 4. Otherwise the exit panel opens (`KmExit::Show` toggles it; an open
//!    exit panel is itself a counted window, so step 3 closes it).

use crate::{HudPopup, ServerAction, UiEvent, UiModel, WindowId, WorldSnapshot};

/// The close event of every open world-state service window.
pub(crate) fn world_windows(world: &WorldSnapshot) -> Vec<UiEvent> {
    let mut closes = Vec::new();
    if world.equipment_upgrade.open {
        closes.push(UiEvent::EquipmentWorkshop(
            crate::equipment_workshop::EquipmentWorkshopUiEvent::Close,
        ));
    }
    if world.equipment_refine.open {
        closes.push(UiEvent::EquipmentRefine(
            crate::equipment_refine::EquipmentRefineUiEvent::Close,
        ));
    }
    if world.equipment_inlay.open {
        closes.push(UiEvent::EquipmentInlay(
            crate::equipment_inlay::EquipmentInlayUiEvent::Close,
        ));
    }
    if world.equipment_recycle.open {
        closes.push(UiEvent::EquipmentRecycle(
            crate::equipment_recycle::EquipmentRecycleUiEvent::Close,
        ));
    }
    if world.auto_enhance.available {
        closes.push(UiEvent::AutoEnhance(
            crate::auto_enhance::AutoEnhanceUiEvent::Close,
        ));
    }
    closes
}

/// Handle `ShowExit` (Esc) for world-state service windows and inspected guild.
/// Returns `Some(actions)` when at least one world window was closed.
pub(crate) fn close_world_windows(
    model: &mut UiModel,
    world: &mut WorldSnapshot,
) -> Option<Vec<ServerAction>> {
    let closes = world_windows(world);
    let inspected = crate::player_sheet::shown_guild(model, world).is_some();
    if model.locked_target_id.is_some() || (closes.is_empty() && !inspected) {
        return None;
    }
    world.inspected_guild = None;
    let mut out = Vec::new();
    for close in closes {
        out.extend(crate::reduce::dispatch_with_world(model, close, world));
    }
    close_all(model, &mut out);
    Some(out)
}

/// `CloseAllWindow` for the UI model: every window, popup and menu.
pub(crate) fn close_all(model: &mut UiModel, out: &mut Vec<ServerAction>) {
    let open: Vec<WindowId> = WindowId::ALL
        .into_iter()
        .filter(|id| model.is_open(*id))
        .collect();
    model.hud_popup = None;
    model.player_menu = None;
    model.chat_player_menu = None;
    for id in open {
        out.extend(crate::reduce::reduce_event(model, UiEvent::CloseWindow(id)));
    }
}

pub(crate) fn show_exit(model: &mut UiModel, standing: bool, out: &mut Vec<ServerAction>) {
    if model.locked_target_id.is_some() {
        if standing {
            model.locked_target_id = None;
        } else {
            model.chat_notice = Some(crate::tr!("只有在站立状态下才能取消目标").into());
        }
        return;
    }
    let open: Vec<WindowId> = WindowId::ALL
        .into_iter()
        .filter(|id| model.is_open(*id))
        .collect();
    let menus_open = model.player_menu.is_some() || model.chat_player_menu.is_some();
    if open.is_empty() && model.hud_popup.is_none() && !menus_open {
        model.hud_popup = Some(HudPopup::Exit);
        return;
    }
    close_all(model, out);
}
