//! The window state the browser tests read.

use super::*;

/// The UiModel state as JSON (moved out of core; for the `xlqy_ui_state()` hook).
pub(super) fn model_state_json(m: &ui::UiModel) -> String {
    let mounted = FBS_WORLD
        .lock()
        .ok()
        .and_then(|world| world.as_ref().map(|world| world.char.mount))
        .unwrap_or(false);
    let open: Vec<&str> = m
        .z_order
        .iter()
        .filter(|id| m.is_open(**id))
        .map(|id| id.name())
        .collect();
    let z: Vec<&str> = m.z_order.iter().map(|id| id.name()).collect();
    let carried = m
        .carried
        .as_ref()
        .map(|c| json!({ "source": c.source.name(), "name": c.item.name, "qty": c.item.qty }));
    let modal = m.modal.as_ref().map(|md| match md {
        ui::Modal::Dialogue => "Dialogue".to_string(),
        ui::Modal::Confirm { msg, .. } => format!("Confirm:{msg}"), ui::Modal::Notice { msg, .. } => format!("Notice:{msg}"),
        ui::Modal::Input { prompt, .. } => format!("Input:{prompt}"),
        ui::Modal::TradeGoldInput { prompt, .. } => format!("TradeGoldInput:{prompt}"),
        ui::Modal::CraftQuantityInput { prompt, .. } => {
            format!("CraftQuantityInput:{prompt}")
        }
        ui::Modal::StoreGoldInput { prompt, .. } => format!("StoreGoldInput:{prompt}"),
        ui::Modal::ShopQuantityInput { prompt, .. } => {
            format!("ShopQuantityInput:{prompt}")
        }
        ui::Modal::VendingAdvertisementInput { prompt, .. } => {
            format!("VendingAdvertisementInput:{prompt}")
        }
        ui::Modal::VendingPriceInput { prompt, .. } => {
            format!("VendingPriceInput:{prompt}")
        }
        ui::Modal::VendingQuantityInput { prompt, .. } => {
            format!("VendingQuantityInput:{prompt}")
        }
    });
    let windows = ui::WindowId::ALL.map(|id| {
        let state = m.win(id);
        json!({
            "id": id.name(),
            "open": state.is_some_and(|state| state.open),
            "tab": state.map_or(0, |state| state.tab),
            "selected": state.map_or(0, |state| state.selected),
            "scroll": state.map_or(0.0, |state| state.scroll),
        })
    });
    json!({ "open": open, "z_order": z, "windows": windows,
        "mounted": mounted,
        "carried": carried, "picked_skill": m.picked_skill,
        "current_quick_skill": m.current_quick_skill, "modal": modal,
        "modal_draft": m.modal_draft,
        "chat_channel": m.chat_channel.name(),
        "chat_channel_enabled": m.chat_channel_enabled,
        "chat_channel_menu_open": m.chat_channel_menu_open,
        "chat_focus": format!("{:?}", m.chat_focus),
        "chat_notice": m.chat_notice,
        "chat_target": m.chat_target,
        "chat_player_menu": m.chat_player_menu,
        "chat_player_menu_anchor": m.chat_player_menu_anchor, "player_menu": m.player_menu.as_ref().map(|menu| json!({"name": menu.name, "anchor": menu.anchor, "source": format!("{:?}", menu.source)})),
        "chat_scroll": m.chat_scroll,
        "system_log_scroll": m.system_log_scroll,
        "chat_target_history": m.chat_target_history,
        "chat_draft_history": m.chat_draft_history,
        "chat_history_menu": m.chat_history_menu.map(|kind| format!("{kind:?}")),
        "chat_draft": m.chat_draft,
        "chat_colors": m.chat_colors,
        "chat_color_menu_open": m.chat_color_menu_open,
        "chat_clear_confirmation": m.chat_clear_confirmation,
        "hud_popup": m.hud_popup.map(|popup| format!("{popup:?}")),
        "help_index": m.help_index,
        "pk_mode": m.pk.mode,
        "logout_countdown": m.pk.logout_countdown.map(|countdown| countdown.shown_seconds()),
        "minimap_state": m.minimap_state,
        "pending_alloc": m.pending_alloc,
        "system": {
            "screen_mode": format!("{:?}", m.screen_mode),
            "options": ui::SystemOption::ALL.map(|option| json!({
                "id": format!("{:?}", option),
                "label": option.label(),
                "checked": m.system_options[option.index()],
            })),
        },
        "ranking": {
            "category": m.ranking.selected as u8,
            "loading": m.ranking.view().loading,
            "selected_row": m.ranking.selected_row,
            "category_scroll": m.ranking.category_scroll,
            "row_scroll": m.ranking.row_scroll,
            "columns": m.ranking.view().columns,
            "rows": m.ranking.view().rows.iter().map(|row| &row.cells).collect::<Vec<_>>(),
        },
        "assistant": {
            "window_position": m.assistant.window.position,
            "pending_apply": m.assistant.window.pending_apply,
            "running": m.assistant.runtime.running,
            "selected_tab": m.assistant.runtime.selected_tab.title(),
            "ticks": m.assistant.runtime.ticks,
            "target_id": m.assistant.runtime.target_id,
            "target_name": m.assistant.runtime.target_name,
            "kills": m.assistant.runtime.kills,
            "activity": format!("{:?}", m.assistant.runtime.activity),
            "auto_attack": m.assistant.config.auto_attack,
            "auto_pickup": m.assistant.config.auto_pickup,
            "auto_eat": m.assistant.config.auto_eat,
            "auto_sit": m.assistant.config.auto_sit,
            "auto_gather": m.assistant.config.auto_gather,
            "auto_dig": m.assistant.config.auto_dig,
            "auto_peel": m.assistant.config.auto_peel,
            "auto_escape": m.assistant.config.auto_escape,
            "show_life": m.assistant.config.show_life,
        } })
    .to_string()
}
