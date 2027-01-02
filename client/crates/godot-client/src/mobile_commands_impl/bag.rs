//! Bag, equipment, pets and the storage.

use super::{Context, MobileCmd};
use crate::{bag_shop_commands, ui};

pub(super) fn run(cmd: MobileCmd, context: &mut Context) -> Option<MobileCmd> {
    let world = context.world;
    let actions = &mut *context.actions;
    let ui_events = &mut *context.ui_events;
    match cmd.verb.as_str() {
        "use_bag" => {
            if let Ok(slot) = u32::try_from(cmd.a) {
                crate::play_sound("assets/ui/items/place.wav");
                ui_events.push(ui::UiEvent::UseSlot(ui::SlotRef::Bag(slot)));
            }
        }
        // 批量使用: `b` uses of the stack; the server stops at its end.
        "use_bag_many" => {
            if let (Ok(bag_slot), Ok(quantity)) = (u16::try_from(cmd.a), u32::try_from(cmd.b)) {
                if quantity > 0 {
                    crate::play_sound("assets/ui/items/place.wav");
                    actions.push_typed(xlqy_app::ClientCommand::UseBagItems {
                        bag_slot,
                        quantity: u16::try_from(quantity).unwrap_or(u16::MAX),
                    });
                }
            }
        }
        "equip_bag" => {
            if let Ok(bag_slot) = u16::try_from(cmd.a) {
                crate::play_sound("assets/ui/items/place.wav");
                actions.push_typed(xlqy_app::ClientCommand::Equip { bag_slot });
            }
        }
        "unequip" => {
            if let Some(equip_slot) = u32::try_from(cmd.a).ok().and_then(ui::EquipSlot::from_idx) {
                crate::play_sound("assets/ui/items/place.wav");
                actions.push_typed(xlqy_app::ClientCommand::Unequip { equip_slot });
            }
        }
        // Shared checks and questions: see `bag_shop_commands.rs`.
        "bind_skill" | "split_bag" | "bind_item" | "pet_rename" | "sell_bag" | "destroy_bag"
        | "move_item" | "bind_quick_item" | "unbind_quick_item" | "to_storage" | "from_storage"
        | "shop_buy" | "shop_sell" | "shop_repair_all" => {
            ui_events.extend(bag_shop_commands::events(&cmd, world));
        }
        "sort_bag" => ui_events.push(ui::UiEvent::SortBag),
        "toggle_bag_lock" => {
            ui_events.push(ui::UiEvent::InventoryLockToggle {
                locked: world.item_locked,
            });
        }
        "storage_batch" => {
            let picks: Option<Vec<(u16, u64)>> = cmd
                .arg
                .split(',')
                .map(|entry| {
                    let (slot, guard) = entry.split_once(':')?;
                    Some((slot.parse().ok()?, guard.parse().ok()?))
                })
                .collect();
            if let (0 | 1, Some(picks)) = (cmd.a, picks) {
                ui_events.push(ui::UiEvent::StoreBatch {
                    deposit: cmd.a == 1,
                    picks,
                });
            }
        }
        "storage_gold" => {
            let amount = i64::from(cmd.b).max(0);
            if amount > 0 {
                let signed = if cmd.a >= 0 { amount } else { -amount };
                if let Ok(c) =
                    xlqy_app::ClientCommand::try_from(ui::ServerAction::TransferStoreGold {
                        amount: signed,
                    })
                {
                    actions.push_typed(c);
                }
            }
        }
        "storage_close" => {
            ui_events.push(ui::UiEvent::CloseWindow(ui::WindowId::Storage));
        }
        _ => return Some(cmd),
    }
    None
}
