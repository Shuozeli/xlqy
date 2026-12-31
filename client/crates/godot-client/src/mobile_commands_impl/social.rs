//! Teams, friends, enemies and other players' pages.

use super::{Context, MobileCmd};
use crate::{social_commands, ui};

pub(super) fn run(cmd: MobileCmd, context: &mut Context) -> Option<MobileCmd> {
    let world = context.world;
    let model = &mut *context.model;
    let actions = &mut *context.actions;
    let ui_events = &mut *context.ui_events;
    match cmd.verb.as_str() {
        "team_new" => {
            actions.push_typed(xlqy_app::ClientCommand::Team(xlqy_app::TeamCommand::Create));
        }
        "team_leave" => {
            actions.push_typed(xlqy_app::ClientCommand::Team(xlqy_app::TeamCommand::Leave));
        }
        "team_invite" => {
            let target = cmd.arg.trim().to_string();
            if !target.is_empty() {
                crate::player_menu::invite(world, target, actions);
            }
        }
        "player_menu_team" => {
            let at = [cmd.a, cmd.b].map(|v| i16::try_from(v).unwrap_or(0));
            if let Some(menu) = xlqy_core::PlayerMenu::for_team_member(world, &cmd.arg, at) {
                ui_events.push(ui::UiEvent::PlayerMenuOpened(menu));
            }
        }
        "player_menu_act" => {
            crate::player_menu::choose(&cmd.arg, world, model, actions, ui_events);
        }
        "player_menu_close" => crate::player_menu::close(&cmd.arg, model),
        "team_apply" => {
            let leader = cmd.arg.trim().to_string();
            if !leader.is_empty() {
                actions.push_typed(xlqy_app::ClientCommand::Team(
                    xlqy_app::TeamCommand::Apply { leader },
                ));
            }
        }
        "team_kick" => {
            let target = if !cmd.arg.trim().is_empty() {
                Some(cmd.arg.trim().to_string())
            } else {
                usize::try_from(cmd.a)
                    .ok()
                    .and_then(|i| world.team.members.get(i))
                    .map(|m| m.name.clone())
            };
            if let Some(target) = target.filter(|s| !s.is_empty()) {
                actions.push_typed(xlqy_app::ClientCommand::Team(xlqy_app::TeamCommand::Kick {
                    target,
                }));
            }
        }
        "team_transfer" => {
            let target = if !cmd.arg.trim().is_empty() {
                Some(cmd.arg.trim().to_string())
            } else {
                usize::try_from(cmd.a)
                    .ok()
                    .and_then(|i| world.team.members.get(i))
                    .map(|m| m.name.clone())
            };
            if let Some(target) = target.filter(|s| !s.is_empty()) {
                actions.push_typed(xlqy_app::ClientCommand::Team(
                    xlqy_app::TeamCommand::TransferLeader { target },
                ));
            }
        }
        "team_exp_mode" => {
            if let Ok(mode) = u8::try_from(cmd.a) {
                actions.push_typed(xlqy_app::ClientCommand::Team(
                    xlqy_app::TeamCommand::SetExpMode { mode: mode.min(1) },
                ));
            }
        }
        "team_item_mode" => {
            if let Ok(mode) = u8::try_from(cmd.a) {
                actions.push_typed(xlqy_app::ClientCommand::Team(
                    xlqy_app::TeamCommand::SetItemMode { mode: mode.min(2) },
                ));
            }
        }
        "team_locate" => ui_events.push(ui::UiEvent::SeePlayer(
            ui::player_sheet::SheetPage::Coordinates,
            cmd.arg,
        )),
        "inspect_player" => {
            use ui::player_sheet::SheetPage;
            let page = match cmd.a {
                1 => SheetPage::Attributes,
                2 => SheetPage::Equipment,
                _ => SheetPage::Profile,
            };
            ui_events.push(ui::UiEvent::SeePlayer(page, cmd.arg));
        }
        "close_userdata" => {
            ui_events.push(ui::UiEvent::CloseWindow(ui::WindowId::UserData));
        }
        "follow_player" => {
            let target = cmd.arg.trim();
            if let Some(ent) = world
                .entities
                .iter()
                .find(|e| e.kind == "player" && (e.name == target || e.id == target))
            {
                ui_events.push(ui::UiEvent::MinimapWalk {
                    x: ent.x as i32,
                    y: ent.y as i32,
                });
            }
        }
        "friend_add" => {
            let name = cmd.arg.trim().to_string();
            if !name.is_empty() {
                actions.push_typed(xlqy_app::ClientCommand::FriendAdd { name });
            }
        }
        "friend_del" => social_commands::friend_delete(&cmd.arg, world, ui_events),
        "enemy_set" => {
            let name = cmd.arg.trim().to_string();
            if !name.is_empty() {
                actions.push_typed(xlqy_app::ClientCommand::FriendRelationSet {
                    name,
                    kind: xlqy_app::FriendRelationKind::Enemy,
                    present: cmd.a != 0,
                });
            }
        }
        "block_set" => {
            let name = cmd.arg.trim().to_string();
            if !name.is_empty() {
                actions.push_typed(xlqy_app::ClientCommand::FriendRelationSet {
                    name,
                    kind: xlqy_app::FriendRelationKind::Blocked,
                    present: cmd.a != 0,
                });
            }
        }
        _ => return Some(cmd),
    }
    None
}
