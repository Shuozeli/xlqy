//! Trading face to face.

use super::{slots::first_free_trade_slot, Context, MobileCmd};
use crate::{social_commands, ui};

pub(super) fn run(cmd: MobileCmd, context: &mut Context) -> Option<MobileCmd> {
    let world = context.world;
    let model = &mut *context.model;
    let actions = &mut *context.actions;
    let ui_events = &mut *context.ui_events;
    match cmd.verb.as_str() {
        "nearby_trade" => {
            let arg = cmd.arg.trim();
            let nearby = ui::nearby_players(world);
            let target_id = if !arg.is_empty() {
                world
                    .entities
                    .iter()
                    .find(|e| e.kind == "player" && (e.id == arg || e.name == arg))
                    .map(|e| e.id.clone())
                    .or_else(|| {
                        nearby
                            .iter()
                            .find(|p| p.id == arg || p.name == arg)
                            .map(|p| p.id.clone())
                    })
                    .unwrap_or_else(|| arg.to_string())
            } else {
                usize::try_from(cmd.a)
                    .ok()
                    .and_then(|idx| nearby.get(idx))
                    .and_then(|p| {
                        if !p.id.trim().is_empty() {
                            Some(p.id.clone())
                        } else {
                            world
                                .entities
                                .iter()
                                .find(|e| e.kind == "player" && e.name == p.name)
                                .map(|e| e.id.clone())
                        }
                    })
                    .unwrap_or_default()
            };
            if !target_id.is_empty() {
                actions.push_typed(xlqy_app::ClientCommand::TradeRequest { target_id });
            }
        }
        "trade_add" => {
            if let Ok(bag_slot) = u16::try_from(cmd.a) {
                let offer_slot = if cmd.b >= 0 {
                    u8::try_from(cmd.b).ok()
                } else {
                    first_free_trade_slot(world)
                };
                if let Some(offer_slot) = offer_slot {
                    actions.push_typed(xlqy_app::ClientCommand::Trade {
                        intent: ui::TradeIntent::AddItem {
                            bag_slot,
                            offer_slot,
                        },
                    });
                } else {
                    ui_events.push(social_commands::no_room("交易栏"));
                }
            }
        }
        "trade_remove" => {
            if let Ok(offer_slot) = u8::try_from(cmd.a) {
                actions.push_typed(xlqy_app::ClientCommand::Trade {
                    intent: ui::TradeIntent::RemoveItem { offer_slot },
                });
            }
        }
        "trade_gold" => {
            // The desktop's question and its answer: more than the purse
            // holds becomes the whole purse.
            ui_events.push(ui::UiEvent::TradeGoldInputRequested);
            ui_events.push(ui::UiEvent::ModalInput(cmd.a.max(0).to_string()));
        }
        "trade_lock" => ui_events.push(ui::UiEvent::TradeAction(ui::TradeAct::Lock)),
        "trade_unlock" => ui_events.push(ui::UiEvent::TradeAction(ui::TradeAct::Unlock)),
        "trade_confirm" => ui_events.push(ui::UiEvent::TradeAction(ui::TradeAct::Confirm)),
        "trade_cancel" => ui_events.push(ui::UiEvent::TradeAction(ui::TradeAct::Cancel)),
        "trade_leave" => social_commands::trade_leave(world, model, ui_events),
        _ => return Some(cmd),
    }
    None
}
