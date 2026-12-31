//! The guild window.

use std::sync::atomic::{AtomicU64, Ordering};

use super::{Context, MobileCmd};
use crate::{social_commands, ui};

static NEXT_GUILD_REQ_ID: AtomicU64 = AtomicU64::new(1_000);

pub(super) fn next_guild_req_id() -> u64 {
    NEXT_GUILD_REQ_ID.fetch_add(1, Ordering::Relaxed)
}

pub(super) fn run(cmd: MobileCmd, context: &mut Context) -> Option<MobileCmd> {
    let state = &mut *context.state;
    let world = context.world;
    let model = &mut *context.model;
    let actions = &mut *context.actions;
    let ui_events = &mut *context.ui_events;
    match cmd.verb.as_str() {
        "guild_create" => {
            let name = cmd.arg.trim().to_string();
            if !name.is_empty() {
                actions.push_typed(xlqy_app::ClientCommand::GuildCreate {
                    client_request_id: next_guild_req_id(),
                    expected_revision: world.guild.revision,
                    name,
                });
            }
        }
        "guild_inspect" => {
            let target = cmd.arg.trim().to_string();
            if social_commands::guild_inspect(&target, model, ui_events) {
                if let Some(live) = crate::FBS_WORLD.lock().unwrap().as_mut() {
                    live.inspected_guild = None;
                }
                actions.push_typed(xlqy_app::ClientCommand::GuildInspect {
                    client_request_id: next_guild_req_id(),
                    target,
                });
            }
        }
        "guild_close_inspect" => {
            if let Some(live) = crate::FBS_WORLD.lock().unwrap().as_mut() {
                live.inspected_guild = None;
                crate::FBS_WORLD_REVISION.fetch_add(1, Ordering::AcqRel);
            }
        }
        "guild_apply" => {
            let officer = cmd.arg.trim().to_string();
            if !officer.is_empty() {
                actions.push_typed(xlqy_app::ClientCommand::GuildApply {
                    client_request_id: next_guild_req_id(),
                    expected_revision: world.guild.revision,
                    officer,
                });
            }
        }
        "guild_invite" => {
            let target = cmd.arg.trim().to_string();
            if !target.is_empty() {
                actions.push_typed(xlqy_app::ClientCommand::GuildInvite {
                    client_request_id: next_guild_req_id(),
                    expected_revision: world.guild.revision,
                    target,
                });
            }
        }
        verb @ ("guild_notice" | "guild_rank" | "guild_title" | "guild_kick" | "guild_transfer"
        | "guild_leave" | "guild_donate") => {
            if let Some(act) = social_commands::guild_action(verb) {
                let member = &mut state.prompt_member;
                social_commands::guild_prompt(act, &cmd.arg, world, model, member);
            }
        }
        "guild_notice_del" => {
            let notice_id = usize::try_from(cmd.a)
                .ok()
                .and_then(|idx| world.guild.notices.get(idx))
                .map(|n| n.id)
                .or_else(|| cmd.arg.trim().parse::<u64>().ok());
            if let Some(notice_id) = notice_id {
                actions.push_typed(xlqy_app::ClientCommand::GuildDeleteNotice {
                    client_request_id: next_guild_req_id(),
                    expected_revision: world.guild.revision,
                    notice_id,
                });
            }
        }
        "guild_dissolve" => ui::open_guild_dissolve(model),
        _ => return Some(cmd),
    }
    None
}
