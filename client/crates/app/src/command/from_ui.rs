use xlqy_core::{ServerAction, SlotRef};

use super::from_ui_args::move_slot;
use super::{ClientCommand, CommandError};

/// A typed action that needs editor/runtime context the command layer lacks.
fn unsupported(verb: &str) -> CommandError {
    CommandError::UnsupportedAction { verb: verb.into() }
}

impl TryFrom<ServerAction> for ClientCommand {
    type Error = CommandError;

    fn try_from(action: ServerAction) -> Result<Self, Self::Error> {
        let (verb, arg, idx) = match action {
            ServerAction::AssistantStatistics(_) => {
                return Err(unsupported("assistant-statistics-context"))
            }
            ServerAction::AssistantMedicine(_) => {
                return Err(unsupported("assistant-medicine-editor-context"))
            }
            ServerAction::AssistantProtection(_) => {
                return Err(unsupported("assistant-protection-editor-context"))
            }
            ServerAction::AssistantChat(_) => {
                return Err(unsupported("assistant-chat-editor-context"))
            }
            ServerAction::AssistantBasic(_) => {
                return Err(unsupported("assistant-basic-editor-context"))
            }
            ServerAction::AssistantLearning(discipline) => {
                return Ok(ClientCommand::AssistantLearning(discipline));
            }
            ServerAction::AssistantExchange(command) => {
                return Ok(ClientCommand::AssistantExchange(command));
            }
            ServerAction::AssistantFilters(_) => {
                return Err(unsupported("assistant-filters-editor-context"))
            }
            ServerAction::AssistantSkill(_) => {
                return Err(unsupported("assistant-skill-editor-context"))
            }
            ServerAction::AssistantActivityEnabled { .. } => {
                return Err(unsupported("assistant-activity-editor-context"))
            }
            ServerAction::AssistantWindow(_) => {
                return Err(unsupported("assistant-window-context"))
            }
            ServerAction::OpenGuide(_) => return Err(unsupported("open-guide-shell")),
            ServerAction::RequestRanking(category) => {
                return Ok(ClientCommand::RequestRanking(category))
            }
            ServerAction::RequestPlayerLog(request) => {
                return Ok(ClientCommand::RequestPlayerLog(request))
            }
            ServerAction::Afk(request) => return Ok(ClientCommand::Afk(request)),
            ServerAction::SetLocale(locale) => return Ok(ClientCommand::SetLocale(locale)),
            ServerAction::Welfare(action) => return Ok(ClientCommand::Welfare(action)),
            ServerAction::Mailbox(action) => return Ok(ClientCommand::Mailbox(action)),
            ServerAction::Feedback(request) => return Ok(ClientCommand::Feedback(request)),
            ServerAction::V3(action) => return Ok(ClientCommand::V3(action)),
            ServerAction::EquipmentUpgrade(request) => {
                return Ok(ClientCommand::EquipmentUpgrade(request))
            }
            ServerAction::EquipmentRefine(request) => {
                return Ok(ClientCommand::EquipmentRefine(request))
            }
            ServerAction::EquipmentInlay(request) => {
                return Ok(ClientCommand::EquipmentInlay(request))
            }
            ServerAction::EquipmentRecycle(request) => {
                return Ok(ClientCommand::EquipmentRecycle(request))
            }
            ServerAction::OpenAssistantShop(shop) => {
                return Ok(ClientCommand::OpenShop {
                    shop_id: shop.catalogue_id(),
                    npc_id: String::new(),
                })
            }
            ServerAction::InventoryItem {
                operation,
                bag_slot,
                quantity,
            } => {
                if quantity == 0 {
                    return Err(CommandError::InvalidArgument {
                        verb: "inventory-item".into(),
                        value: "0".into(),
                    });
                }
                return Ok(match operation {
                    xlqy_core::assistant::items::ItemOperation::Use => {
                        ClientCommand::UseBagItem { bag_slot }
                    }
                    xlqy_core::assistant::items::ItemOperation::Sell => ClientCommand::SellItem {
                        shop_id: String::new(),
                        npc_id: String::new(),
                        bag_slot,
                        quantity,
                    },
                });
            }
            ServerAction::Sit => return Ok(ClientCommand::Sit),
            ServerAction::SetPkMode(mode @ 0..=2) => {
                return Ok(ClientCommand::SetPkMode { mode });
            }
            ServerAction::SetPkMode(mode) => {
                return Err(CommandError::InvalidIndex {
                    verb: "set-pk-mode".into(),
                    value: u64::from(mode),
                });
            }
            ServerAction::Quit | ServerAction::ReturnToLogin => return Ok(ClientCommand::Quit),
            ServerAction::ToggleMount | ServerAction::AppearanceAction(_) => {
                return Err(CommandError::UnsupportedAction {
                    verb: "world-context-action".into(),
                });
            }
            ServerAction::MoveItem { from, to } => {
                let (from_container, from) = move_slot(from)?;
                let (to_container, to) = move_slot(to)?;
                return Ok(ClientCommand::MoveItem {
                    from_container,
                    from,
                    to_container,
                    to,
                });
            }
            ServerAction::StoreBatch { deposit, picks } => {
                let capacity = if deposit {
                    xlqy_core::BAG_SLOT_COUNT
                } else {
                    xlqy_core::STORE_SLOT_COUNT
                };
                let mut seen = std::collections::BTreeSet::new();
                if picks.is_empty()
                    || picks.len() > xlqy_core::STORE_BATCH_LIMIT
                    || picks.iter().any(|&(slot, guard)| {
                        guard == 0 || u32::from(slot) >= capacity || !seen.insert(slot)
                    })
                {
                    return Err(CommandError::InvalidArgument {
                        verb: "store-batch".into(),
                        value: "invalid selection".into(),
                    });
                }
                return Ok(ClientCommand::StoreBatch { deposit, picks });
            }
            ServerAction::TransferStoreGold { amount } => {
                if amount == 0 {
                    return Err(CommandError::InvalidArgument {
                        verb: "transfer-store-gold".into(),
                        value: amount.to_string(),
                    });
                }
                return Ok(ClientCommand::TransferStoreGold { amount });
            }
            ServerAction::OpenCashShopMenu => return Ok(ClientCommand::OpenCashShopMenu),
            ServerAction::BuyItem {
                shop_id,
                npc_id,
                item_name,
                quantity,
            } => {
                if shop_id.is_empty() || item_name.is_empty() || quantity == 0 {
                    return Err(CommandError::InvalidArgument {
                        verb: "buy-item".into(),
                        value: item_name,
                    });
                }
                return Ok(ClientCommand::BuyItem {
                    shop_id,
                    npc_id,
                    item_name,
                    quantity,
                });
            }
            ServerAction::SellItem {
                shop_id,
                npc_id,
                bag_slot,
                quantity,
            } => {
                if shop_id.is_empty() || quantity == 0 {
                    return Err(CommandError::InvalidArgument {
                        verb: "sell-item".into(),
                        value: quantity.to_string(),
                    });
                }
                return Ok(ClientCommand::SellItem {
                    shop_id,
                    npc_id,
                    bag_slot,
                    quantity,
                });
            }
            ServerAction::ItemService {
                service,
                container,
                all_items,
                shop_id,
                npc_id,
            } => {
                let (container, slot) = match container {
                    SlotRef::Bag(index) => (1, index),
                    SlotRef::Equip(slot) => (3, u32::from(slot.to_idx())),
                    _ => {
                        return Err(CommandError::InvalidArgument {
                            verb: "item-service".into(),
                            value: container.name(),
                        });
                    }
                };
                return Ok(ClientCommand::ItemService {
                    service,
                    container,
                    slot: u16::try_from(slot).map_err(|_| CommandError::InvalidIndex {
                        verb: "item-service".into(),
                        value: u64::from(slot),
                    })?,
                    all_items,
                    shop_id,
                    npc_id,
                });
            }
            ServerAction::Vending {
                command,
                target_id,
                slot,
                unit_price,
                advertisement,
            } => {
                return Ok(ClientCommand::Vending {
                    command,
                    target_id,
                    slot,
                    unit_price,
                    advertisement,
                });
            }
            ServerAction::BuyVendingItem {
                seller_id,
                slot,
                quantity,
                expected_unit_price,
            } => {
                if seller_id.is_empty() || quantity == 0 {
                    return Err(CommandError::InvalidArgument {
                        verb: "buy-vending-item".into(),
                        value: seller_id,
                    });
                }
                return Ok(ClientCommand::BuyVendingItem {
                    seller_id,
                    slot,
                    quantity,
                    expected_unit_price,
                });
            }
            ServerAction::Trade(intent) => return Ok(ClientCommand::Trade { intent }),
            ServerAction::Discard { target, guard } => {
                use xlqy_core::DiscardTarget;
                if guard == 0 {
                    return Err(unsupported("discard-without-confirmation"));
                }
                match target.slot() {
                    SlotRef::Bag(slot) if slot < xlqy_core::BAG_SLOT_COUNT => {}
                    SlotRef::LifeSkill(slot)
                        if slot < xlqy_core::craft_start::CRAFT_SLOTS as u32 => {}
                    _ => return Err(unsupported("invalid-discard-slot")),
                }
                return Ok(match target {
                    DiscardTarget::Drop { slot, quantity } if quantity > 0 => {
                        ClientCommand::DropItem {
                            bag_slot: slot,
                            quantity,
                            discard_guard: guard,
                        }
                    }
                    DiscardTarget::Menu(slot) => ClientCommand::ItemCommand {
                        command: 6,
                        container: 0,
                        slot,
                        value: String::new(),
                        discard_guard: guard,
                    },
                    DiscardTarget::Craft(_) => ClientCommand::Craft {
                        action: 20,
                        recipe: String::new(),
                        quantity: 1,
                        discard_guard: guard,
                    },
                    _ => return Err(unsupported("invalid-discard")),
                });
            }
            ServerAction::Craft {
                action,
                recipe,
                quantity,
            } => {
                // 认主/复活/驯化/修理/销毁 carry the original empty name.
                let missing = recipe.is_empty() && xlqy_core::craft_start::needs_recipe(action);
                if action == 20
                    || action > xlqy_core::craft_start::ENHANCE_ACTION
                    || missing
                    || !(1..=99).contains(&quantity)
                {
                    return Err(CommandError::InvalidArgument {
                        verb: "craft".into(),
                        value: recipe,
                    });
                }
                return Ok(ClientCommand::Craft {
                    discard_guard: 0,
                    action,
                    recipe,
                    quantity,
                });
            }
            ServerAction::CraftPrompt { action } => {
                if !matches!(action, 14 | 15) {
                    return Err(CommandError::InvalidArgument {
                        verb: "craft-prompt".into(),
                        value: action.to_string(),
                    });
                }
                return Ok(ClientCommand::CraftPrompt { action });
            }
            ServerAction::Chat { channel, text, to, show } => {
                if channel > xlqy_core::chat_channel::PRIVATE
                    || text.trim().is_empty()
                    || (channel == xlqy_core::chat_channel::PRIVATE && to.trim().is_empty())
                {
                    return Err(CommandError::InvalidArgument {
                        verb: "chat".into(),
                        value: text,
                    });
                }
                return Ok(ClientCommand::Chat { channel, text, to, show });
            }
            ServerAction::NavigateTaskNpc { query_index } => {
                return Err(CommandError::InvalidIndex {
                    verb: "navigate-task-npc".into(),
                    value: query_index as u64,
                });
            }
            ServerAction::NavigateNpc { name, .. } => {
                return Err(CommandError::InvalidArgument {
                    verb: "navigate-npc".into(),
                    value: name,
                });
            }
            ServerAction::GoTo(link) => {
                return Err(CommandError::InvalidArgument {
                    verb: "go-to".into(),
                    value: link.shown(),
                });
            }
            ServerAction::Act { verb, arg, idx } => (verb, arg, idx),
        };
        super::from_ui_verb::verb_command(verb, arg, idx)
    }
}
