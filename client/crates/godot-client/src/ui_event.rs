//! What one step of the player changes and sends.

use std::sync::{atomic::Ordering, LazyLock};

use crate::runtime::inbox::*;
use crate::{actions::Actions, assistant, assistant_window, net, tutorial_page, ui};

pub(crate) static EMPTY_WORLD: LazyLock<ui::WorldSnapshot> = LazyLock::new(Default::default);

pub(crate) fn edit_config(edit: impl FnOnce(&mut xlqy_wire::AssistantConfigEditor)) {
    edit(&mut ASSISTANT_SERVER_VIEW.lock().unwrap().config_editor);
}

pub fn apply_ui_event(model: &mut ui::UiModel, event: ui::UiEvent, actions: &mut Actions) {
    let outgoing = if let Ok(mut world) = FBS_WORLD.lock() {
        let world = world.get_or_insert_with(Default::default);
        let out = ui::dispatch_with_world(model, event, world);
        FBS_WORLD_REVISION.fetch_add(1, Ordering::AcqRel);
        out
    } else {
        ui::reduce(model, event)
    };
    for action in outgoing {
        match action {
            ui::ServerAction::AssistantStatistics(act) => assistant::statistics::dispatch(act),
            ui::ServerAction::AssistantWindow(cmd) => assistant_window::dispatch(cmd, model),
            ui::ServerAction::AssistantMedicine(edit) => ASSISTANT_SERVER_VIEW
                .lock()
                .unwrap()
                .config_editor
                .edit_medicine(edit),
            ui::ServerAction::AssistantProtection(edit) => ASSISTANT_SERVER_VIEW
                .lock()
                .unwrap()
                .config_editor
                .edit_protection(edit),
            ui::ServerAction::AssistantChat(edit) => edit_config(|e| e.edit_chat(edit)),
            ui::ServerAction::AssistantBasic(edit) => edit_config(|e| e.edit_basic(edit)),
            ui::ServerAction::AssistantFilters(cmd) => edit_config(|e| e.edit_filters(cmd)),
            ui::ServerAction::AssistantSkill(edit) => edit_config(|e| e.edit_skill(edit)),
            ui::ServerAction::AssistantActivityEnabled { kind, enabled } => {
                let mut server = ASSISTANT_SERVER_VIEW.lock().unwrap();
                if server.config_editor.editable() && kind <= 4 {
                    server.config_editor.set_activity_enabled(kind, enabled);
                }
            }
            ui::ServerAction::Act { verb, arg, idx } => actions.push(&verb, &arg, idx),
            ui::ServerAction::Sit => {
                let alive = FBS_WORLD
                    .lock()
                    .ok()
                    .and_then(|w| w.as_ref().map(|w| !w.char.dead))
                    .unwrap_or(false);
                if alive {
                    *PENDING_ANIM.lock().unwrap() = Some(PendingActorAction {
                        action: "打坐".into(),
                        direction: None,
                    });
                }
                if let Ok(cmd) = xlqy_app::ClientCommand::try_from(ui::ServerAction::Sit) {
                    actions.push_typed(cmd);
                }
            }
            action @ (ui::ServerAction::Trade(_)
            | ui::ServerAction::AssistantLearning(_)
            | ui::ServerAction::AssistantExchange(_)
            | ui::ServerAction::Chat { .. }
            | ui::ServerAction::Discard { .. }
            | ui::ServerAction::Craft { .. }
            | ui::ServerAction::CraftPrompt { .. }
            | ui::ServerAction::MoveItem { .. }
            | ui::ServerAction::StoreBatch { .. }
            | ui::ServerAction::TransferStoreGold { .. }
            | ui::ServerAction::OpenCashShopMenu
            | ui::ServerAction::OpenAssistantShop(_)
            | ui::ServerAction::RequestRanking(_)
            | ui::ServerAction::RequestPlayerLog(_)
            | ui::ServerAction::Afk(_)
            | ui::ServerAction::Welfare(_)
            | ui::ServerAction::Mailbox(_)
            | ui::ServerAction::Feedback(_)
            | ui::ServerAction::BuyItem { .. }
            | ui::ServerAction::SellItem { .. }
            | ui::ServerAction::InventoryItem { .. }
            | ui::ServerAction::ItemService { .. }
            | ui::ServerAction::Vending { .. }
            | ui::ServerAction::BuyVendingItem { .. }
            | ui::ServerAction::EquipmentUpgrade(_)
            | ui::ServerAction::EquipmentRefine(_)
            | ui::ServerAction::EquipmentInlay(_)
            | ui::ServerAction::EquipmentRecycle(_)
            | ui::ServerAction::SetPkMode(_)
            | ui::ServerAction::V3(_)) => {
                if let Ok(cmd) = xlqy_app::ClientCommand::try_from(action) {
                    actions.push_typed(cmd);
                }
            }
            action @ (ui::ServerAction::Quit | ui::ServerAction::ReturnToLogin) => {
                let kind = match action {
                    ui::ServerAction::Quit => xlqy_app::LogoutKind::Quit,
                    _ => xlqy_app::LogoutKind::ReturnToLogin,
                };
                if let Ok(cmd) = xlqy_app::ClientCommand::try_from(action) {
                    actions.push_typed(cmd);
                    SESSION_INBOX
                        .lock()
                        .unwrap()
                        .push(xlqy_app::SessionEvent::LogoutRequested(kind));
                }
            }
            ui::ServerAction::NavigateTaskNpc { query_index } => {
                actions.push_task_navigation(query_index);
            }
            ui::ServerAction::NavigateNpc { x, y, .. } => {
                actions.push_npc_navigation(x, y);
            }
            // The phone's guide walks its links (`guide_link`).
            ui::ServerAction::GoTo(_) => {}
            ui::ServerAction::SetLocale(locale) => {
                net::remember_locale(locale);
                net::send_set_locale(locale);
            }
            ui::ServerAction::OpenGuide(topic) => tutorial_page::open(topic),
            ui::ServerAction::ToggleMount => {
                let mounted = FBS_WORLD
                    .lock()
                    .ok()
                    .and_then(|w| w.as_ref().map(|w| w.char.mount))
                    .unwrap_or(false);
                actions.push_typed(xlqy_app::ClientCommand::SetMount { mounted: !mounted });
            }
            ui::ServerAction::AppearanceAction(act) => actions.push_appearance_action(act),
        }
    }
}
