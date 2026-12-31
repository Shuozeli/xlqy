//! Making items, the workshop and recycling.

use xlqy_core::craft_box::CraftBoxUiEvent;

use super::{Context, MobileCmd};
use crate::ui;

pub(super) fn run(cmd: MobileCmd, context: &mut Context) -> Option<MobileCmd> {
    let world = context.world;
    let model = &mut *context.model;
    let ui_events = &mut *context.ui_events;
    match cmd.verb.as_str() {
        "craft_op" => {
            if let Ok(op) = u8::try_from(cmd.a) {
                ui_events.push(ui::UiEvent::SelectCraftOperation(op));
            }
        }
        "craft_recipe" => {
            if let Ok(idx) = usize::try_from(cmd.a) {
                ui_events.push(ui::UiEvent::SelectCraftRecipe(idx));
            }
        }
        // The box: `crate::craft_box` in the shared core picks the slots.
        "craft_add_bag" => {
            if let Ok(slot) = u32::try_from(cmd.a) {
                ui_events.push(ui::UiEvent::CraftBox(CraftBoxUiEvent::Put(
                    ui::SlotRef::Bag(slot),
                )));
            }
        }
        "craft_stage_equip" => {
            if let Some(slot) = u32::try_from(cmd.a).ok().and_then(ui::EquipSlot::from_idx) {
                ui_events.push(ui::UiEvent::CraftBox(CraftBoxUiEvent::Put(
                    ui::SlotRef::Equip(slot),
                )));
            }
        }
        "craft_remove" => {
            if let Ok(slot) = u32::try_from(cmd.a) {
                ui_events.push(ui::UiEvent::CraftBox(CraftBoxUiEvent::Take(slot)));
            }
        }
        "craft_return_all" => {
            ui_events.push(ui::UiEvent::CraftBox(CraftBoxUiEvent::ReturnAll));
        }
        "craft_start" => {
            let quantity = u8::try_from(cmd.a.clamp(1, 99)).unwrap_or(1);
            ui_events.push(ui::UiEvent::CraftBox(CraftBoxUiEvent::Start { quantity }));
        }
        // 去获取 on the 说明 page of 工坊: the activity page it names.
        "workshop_source" => {
            ui_events.extend(crate::daily_projection::select_tab(model, &cmd.arg));
        }
        "workshop_close" => {
            ui_events.push(ui::UiEvent::EquipmentWorkshop(
                xlqy_core::equipment_workshop::EquipmentWorkshopUiEvent::Close,
            ));
        }
        "recycle_toggle" => {
            if let Ok(bit) = u8::try_from(cmd.a) {
                let next_mask = world.equipment_recycle.class_mask ^ (1u8 << bit.min(3));
                ui_events.push(ui::UiEvent::EquipmentRecycle(
                    xlqy_core::equipment_recycle::EquipmentRecycleUiEvent::SetMask(next_mask),
                ));
            }
        }
        "recycle_exec" => {
            let mask = world.equipment_recycle.class_mask;
            ui_events.push(ui::UiEvent::EquipmentRecycle(
                xlqy_core::equipment_recycle::EquipmentRecycleUiEvent::Recycle(mask),
            ));
        }
        "recycle_decompose" => {
            let mask = world.equipment_recycle.class_mask;
            ui_events.push(ui::UiEvent::EquipmentRecycle(
                xlqy_core::equipment_recycle::EquipmentRecycleUiEvent::Decompose(mask),
            ));
        }
        "recycle_auto" => {
            // arg: "on" (a = 0/1), "level" (a = cap, 0 = none), "class" (a = bit).
            // The rules the page shows, which are not the empty ones the
            // server keeps for a character that never chose any.
            let Some(mut auto) =
                xlqy_core::equipment_recycle::view(&world.equipment_recycle).map(|v| v.auto)
            else {
                return None;
            };
            match cmd.arg.as_str() {
                "on" => auto.enabled = cmd.a != 0,
                "level" => auto.max_level = cmd.a.clamp(0, 120) as u8,
                "class" => auto.class_mask ^= 1 << cmd.a.clamp(0, 3),
                _ => return None,
            }
            let mask = world.equipment_recycle.class_mask;
            ui_events.push(ui::UiEvent::EquipmentRecycle(
                xlqy_core::equipment_recycle::EquipmentRecycleUiEvent::SetAuto(mask, auto),
            ));
        }
        "recycle_close" => {
            ui_events.push(ui::UiEvent::EquipmentRecycle(
                xlqy_core::equipment_recycle::EquipmentRecycleUiEvent::Close,
            ));
        }
        _ => return Some(cmd),
    }
    None
}
