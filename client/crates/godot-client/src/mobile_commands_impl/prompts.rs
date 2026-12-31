//! Questions the player answers.

use super::{Context, MobileCmd};
use crate::{social_commands, ui};

pub(super) fn run(cmd: MobileCmd, context: &mut Context) -> Option<MobileCmd> {
    let state = &mut *context.state;
    let world = context.world;
    let model = &mut *context.model;
    let ui_events = &mut *context.ui_events;
    match cmd.verb.as_str() {
        "modal_confirm" => ui_events.push(ui::UiEvent::ModalConfirm),
        "modal_input" => {
            let member = &mut state.prompt_member;
            social_commands::submit_prompt(cmd.arg, world, model, member, ui_events);
        }
        "modal_cancel" => ui_events.push(ui::UiEvent::ModalCancel),
        "prompt_decide" => {
            let accept = cmd.a != 0;
            let parts: Vec<&str> = cmd.arg.splitn(2, ':').collect();
            if let [kind, target] = parts.as_slice() {
                match *kind {
                    "team_invite" => ui_events.push(ui::UiEvent::TeamInvitationDecision {
                        leader: (*target).to_string(),
                        accept,
                    }),
                    "team_apply" => ui_events.push(ui::UiEvent::TeamApplicationDecision {
                        applicant: (*target).to_string(),
                        accept,
                    }),
                    "friend_invite" => ui_events.push(ui::UiEvent::FriendInvitationDecision {
                        requester: (*target).to_string(),
                        accept,
                    }),
                    "trade_invite" => ui_events.push(ui::UiEvent::TradeInvitationDecision {
                        partner_name: (*target).to_string(),
                        accept,
                    }),
                    "guild_invite" => ui_events.push(ui::UiEvent::GuildInvitationDecision {
                        guild_name: (*target).to_string(),
                        accept,
                    }),
                    "guild_apply" => ui_events.push(ui::UiEvent::GuildApplicationDecision {
                        applicant: (*target).to_string(),
                        accept,
                    }),
                    _ => {}
                }
            }
        }
        "ui_raw" => {
            if let Some(ev) = ui::parse_event(cmd.arg.trim(), world) {
                ui_events.push(ev);
            }
        }
        _ => return Some(cmd),
    }
    None
}
