//! Street stalls.

use std::sync::atomic::Ordering;

use super::{
    slots::{first_free_bag_slot, first_free_sale_slot, push_move_item},
    Context, MobileCmd,
};
use crate::{social_commands, ui};

pub(super) fn run(cmd: MobileCmd, context: &mut Context) -> Option<MobileCmd> {
    let world = context.world;
    let actions = &mut *context.actions;
    let ui_events = &mut *context.ui_events;
    match cmd.verb.as_str() {
        "vending_open_seller" => {
            ui_events.push(ui::UiEvent::OpenWindow(ui::WindowId::VendingSeller));
        }
        "vending_stage_bag" => {
            if let Ok(bag_slot) = u32::try_from(cmd.a) {
                if let Some(sale_slot) = first_free_sale_slot(world) {
                    push_move_item(
                        actions,
                        ui::SlotRef::Bag(bag_slot),
                        ui::SlotRef::Sale(sale_slot),
                    );
                } else {
                    ui_events.push(social_commands::no_room("摊位"));
                }
            }
        }
        "vending_unstage" => {
            if let Ok(sale_slot) = u32::try_from(cmd.a) {
                if let Some(bag_slot) = first_free_bag_slot(world) {
                    push_move_item(
                        actions,
                        ui::SlotRef::Sale(sale_slot),
                        ui::SlotRef::Bag(bag_slot),
                    );
                } else {
                    ui_events.push(social_commands::no_room("背包"));
                }
            }
        }
        "vending_set_price" => {
            if let Ok(slot) = u8::try_from(cmd.a) {
                ui_events.push(ui::UiEvent::VendingPriceInputRequested { slot });
            }
        }
        "vending_set_ad" => {
            let ad: String = cmd.arg.trim().chars().take(16).collect();
            if !ad.is_empty() {
                actions.push_typed(xlqy_app::ClientCommand::Vending {
                    command: ui::VendingCommand::SetAdvertisement,
                    target_id: String::new(),
                    slot: 0,
                    unit_price: 0,
                    advertisement: ad,
                });
            }
        }
        "vending_toggle" => {
            ui_events.push(ui::UiEvent::VendingToggleRequested {
                on_sale: world.on_sale,
            });
        }
        "vending_view" => {
            let arg = cmd.arg.trim();
            let target_id = world
                .entities
                .iter()
                .find(|e| e.kind == "player" && (e.id == arg || e.name == arg))
                .map(|e| e.id.clone())
                .unwrap_or_else(|| arg.to_string());
            if !target_id.is_empty() {
                actions.push_typed(xlqy_app::ClientCommand::Vending {
                    command: ui::VendingCommand::View,
                    target_id,
                    slot: 0,
                    unit_price: 0,
                    advertisement: String::new(),
                });
            }
        }
        "vending_buy" => social_commands::stall_buy(cmd.a, world, ui_events),
        "vending_words_open" => {
            let seller_id = if !cmd.arg.trim().is_empty() {
                cmd.arg.trim().to_string()
            } else {
                world
                    .vending
                    .as_ref()
                    .map(|v| v.seller_id.clone())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| format!("entity/player/{}", world.char.name))
            };
            ui_events.push(ui::UiEvent::VendingMessagesRequested { seller_id });
        }
        "vending_word_post" => social_commands::stall_word_post(&cmd.arg, ui_events),
        "vending_word_del" => {
            if let Ok(idx) = u8::try_from(cmd.a) {
                let seller_id = if !cmd.arg.trim().is_empty() {
                    cmd.arg.trim().to_string()
                } else {
                    world
                        .vending_words
                        .as_ref()
                        .map(|w| w.seller_id.clone())
                        .unwrap_or_default()
                };
                actions.push_typed(xlqy_app::ClientCommand::Vending {
                    command: ui::VendingCommand::DeleteWord,
                    target_id: seller_id,
                    slot: idx,
                    unit_price: 0,
                    advertisement: String::new(),
                });
            }
        }
        "vending_close" => {
            ui_events.push(ui::UiEvent::CloseWindow(ui::WindowId::VendingSeller));
            ui_events.push(ui::UiEvent::CloseWindow(ui::WindowId::VendingBuyer));
            ui_events.push(ui::UiEvent::CloseWindow(ui::WindowId::VendingMessages));
            if let Some(live) = crate::FBS_WORLD.lock().unwrap().as_mut() {
                live.vending = None;
                live.vending_words = None;
                crate::FBS_WORLD_REVISION.fetch_add(1, Ordering::AcqRel);
            }
        }
        _ => return Some(cmd),
    }
    None
}
