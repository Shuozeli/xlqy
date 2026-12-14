//! Replaceable boundary between deterministic UI intent encoding and I/O.
//!
//! The browser websocket is only one implementation. Tests use a recording
//! transport, so typed routing and failures require no Bevy app or network
//! connection. Unsupported actions fail before transport; there is no JSON port.

use std::sync::atomic::{AtomicU64, Ordering};
use xlqy_app::{
    ClientCommand, CommandError, FriendRelationKind, GuildDecision,
    ResourceInteraction, TaskCommandKind, TeamCommand,
};
use xlqy_core::{ServerAction, TradeIntent, WorldSnapshot};

static GUILD_CLIENT_REQUEST_ID: AtomicU64 = AtomicU64::new(1);

pub trait UiActionTransport {
    type Error;

    fn send_flatbuffer(&mut self, payload: &[u8]) -> Result<(), Self::Error>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DispatchOutcome {
    Typed,
}

#[derive(Debug, PartialEq, Eq)]
pub enum DispatchError<E> {
    Command(CommandError),
    Transport(E),
}

/// The mouse state a quick-skill cast reads (`KmGame::UseQuickSkill`): the
/// hovered object `m_SelObj` and the mouse world point.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SkillCursor {
    pub hovered_id: Option<String>,
    pub point: Option<(u16, u16)>,
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn dispatch_ui_action<T: UiActionTransport>(
    transport: &mut T,
    world: &WorldSnapshot,
    action: &str,
    argument: &str,
    index: u64,
) -> Result<DispatchOutcome, DispatchError<T::Error>> {
    dispatch_ui_action_at(
        transport,
        world,
        action,
        argument,
        index,
        &SkillCursor::default(),
    )
}

pub fn dispatch_ui_action_at<T: UiActionTransport>(
    transport: &mut T,
    world: &WorldSnapshot,
    action: &str,
    argument: &str,
    index: u64,
    cursor: &SkillCursor,
) -> Result<DispatchOutcome, DispatchError<T::Error>> {
    let invalid_argument = || CommandError::InvalidArgument {
        verb: action.into(),
        value: argument.into(),
    };
    let guild_request_id = || GUILD_CLIENT_REQUEST_ID.fetch_add(1, Ordering::Relaxed);
    let selected_guild_member = || {
        world
            .guild
            .members
            .get(usize::try_from(index).unwrap_or(usize::MAX))
            .map(|member| member.name.clone())
            .ok_or_else(|| invalid_argument())
    };
    let selected_nearby = || {
        xlqy_core::nearby_players(world)
            .into_iter()
            .nth(usize::try_from(index).unwrap_or(usize::MAX))
            .filter(|player| !player.name.trim().is_empty())
            .ok_or_else(invalid_argument)
    };
    let selected_team_member = || {
        world
            .team
            .members
            .get(usize::try_from(index).unwrap_or(usize::MAX))
            .map(|member| member.name.trim())
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .ok_or_else(invalid_argument)
    };
    // The player menu names any nearby player; the Team window selects a row.
    let inspected_player = || match argument.trim() {
        "" => selected_team_member(),
        name => Ok(name.to_owned()),
    };
    let selected_friend = || {
        world
            .friends
            .get(usize::try_from(index).unwrap_or(usize::MAX))
            .map(|friend| friend.name.trim())
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .ok_or_else(invalid_argument)
    };
    let selected_relation = |entries: &[xlqy_core::FriendRow]| {
        entries
            .get(usize::try_from(index).unwrap_or(usize::MAX))
            .map(|entry| entry.name.trim())
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .ok_or_else(invalid_argument)
    };
    let selected_task = || {
        world
            .quests
            .get(usize::try_from(index).unwrap_or(usize::MAX))
            .filter(|task| !task.id.trim().is_empty())
            .ok_or_else(invalid_argument)
    };
    let use_skill = |skill_id: &str| {
        let hovered = cursor
            .hovered_id
            .as_deref()
            .and_then(|id| world.entities.iter().find(|entity| entity.id == id));
        let aim = xlqy_core::source_quick_skill_aim(world, skill_id, hovered, cursor.point);
        ClientCommand::UseSkill {
            skill_id: skill_id.into(),
            target_id: aim.target_id,
            target_x: aim.x,
            target_y: aim.y,
            client_action_id: 0,
        }
    };
    let command = match action {
        "cast" if !argument.is_empty() => use_skill(argument),
        "cast" => return Err(DispatchError::Command(invalid_argument())),
        "quickskill" => {
            let skill_id = world
                .quick_skill_ids
                .get(usize::try_from(index).unwrap_or(usize::MAX))
                .map(String::as_str)
                .filter(|skill_id| !skill_id.is_empty())
                .ok_or_else(|| DispatchError::Command(invalid_argument()))?;
            use_skill(skill_id)
        }
        "quickitem" => {
            let quick_slot = u8::try_from(index)
                .ok()
                .filter(|slot| *slot < 5)
                .ok_or_else(|| DispatchError::Command(invalid_argument()))?;
            world
                .quick_items
                .iter()
                .find(|item| {
                    item.i == i64::from(quick_slot) && item.qty > 0 && !item.name.is_empty()
                })
                .ok_or_else(|| DispatchError::Command(invalid_argument()))?;
            ClientCommand::UseQuickItem { quick_slot }
        }
        "talk" if !argument.is_empty() => ClientCommand::TalkToNpc {
            npc_id: argument.into(),
        },
        "talk" => return Err(DispatchError::Command(invalid_argument())),
        "harvest" | "skin" | "open-treasure" if !argument.is_empty() => {
            let entity = world
                .entities
                .iter()
                .find(|entity| entity.id == argument)
                .ok_or_else(|| DispatchError::Command(invalid_argument()))?;
            let interaction = match (action, entity.interaction) {
                ("harvest", xlqy_core::EntityInteraction::Dig) => ResourceInteraction::Dig,
                ("harvest", xlqy_core::EntityInteraction::Gather) => ResourceInteraction::Gather,
                ("skin", _) if crate::corpse_peeling::is_dead_enemy(entity) => {
                    ResourceInteraction::Item
                }
                ("open-treasure", xlqy_core::EntityInteraction::Item) if entity.kind == "task" => {
                    ResourceInteraction::Item
                }
                _ => return Err(DispatchError::Command(invalid_argument())),
            };
            ClientCommand::ResourceAction {
                npc_id: argument.into(),
                interaction,
            }
        }
        "harvest" | "skin" | "open-treasure" => {
            return Err(DispatchError::Command(invalid_argument()))
        }
        "newteam" => ClientCommand::Team(TeamCommand::Create),
        "leaveteam" => ClientCommand::Team(TeamCommand::Leave),
        "teaminvite" => ClientCommand::Team(TeamCommand::Invite {
            target: if argument.trim().is_empty() {
                selected_nearby().map_err(DispatchError::Command)?.name
            } else {
                argument.trim().to_owned()
            },
        }),
        "teamaccept" if !argument.trim().is_empty() => ClientCommand::Team(TeamCommand::Accept {
            leader: argument.trim().to_owned(),
        }),
        "teamreject" if !argument.trim().is_empty() => ClientCommand::Team(TeamCommand::Reject {
            leader: argument.trim().to_owned(),
        }),
        "teamapply" if !argument.trim().is_empty() => ClientCommand::Team(TeamCommand::Apply {
            leader: argument.trim().to_owned(),
        }),
        "teamapplicationaccept" if !argument.trim().is_empty() => {
            ClientCommand::Team(TeamCommand::AcceptApplication {
                applicant: argument.trim().to_owned(),
            })
        }
        "teamapplicationreject" if !argument.trim().is_empty() => {
            ClientCommand::Team(TeamCommand::RejectApplication {
                applicant: argument.trim().to_owned(),
            })
        }
        "kick" => ClientCommand::Team(TeamCommand::Kick {
            target: selected_team_member().map_err(DispatchError::Command)?,
        }),
        "transferleader" => ClientCommand::Team(TeamCommand::TransferLeader {
            target: selected_team_member().map_err(DispatchError::Command)?,
        }),
        "teamexpmode" => ClientCommand::Team(TeamCommand::SetExpMode {
            mode: u8::try_from(index).map_err(|_| DispatchError::Command(invalid_argument()))?,
        }),
        "teamitemmode" => ClientCommand::Team(TeamCommand::SetItemMode {
            mode: u8::try_from(index).map_err(|_| DispatchError::Command(invalid_argument()))?,
        }),
        "teaminspectattributes" => ClientCommand::Team(TeamCommand::InspectAttributes {
            target: inspected_player().map_err(DispatchError::Command)?,
        }),
        "teamlocate" => ClientCommand::Team(TeamCommand::InspectCoordinates {
            target: selected_team_member().map_err(DispatchError::Command)?,
        }),
        "teaminspectequipment" => ClientCommand::Team(TeamCommand::InspectEquipment {
            target: inspected_player().map_err(DispatchError::Command)?,
        }),
        "friendadd" => ClientCommand::FriendAdd {
            name: if argument.trim().is_empty() {
                selected_nearby().map_err(DispatchError::Command)?.name
            } else {
                argument.trim().to_owned()
            },
        },
        "frienddel" => ClientCommand::FriendRemove {
            name: if argument.trim().is_empty() {
                selected_friend().map_err(DispatchError::Command)?
            } else {
                argument.trim().to_owned()
            },
        },
        "enemyadd" | "enemydel" => ClientCommand::FriendRelationSet {
            name: if argument.trim().is_empty() {
                selected_relation(&world.enemies).map_err(DispatchError::Command)?
            } else {
                argument.trim().to_owned()
            },
            kind: FriendRelationKind::Enemy,
            present: action == "enemyadd",
        },
        "blockadd" | "blockdel" => ClientCommand::FriendRelationSet {
            name: if argument.trim().is_empty() {
                selected_relation(&world.blocked).map_err(DispatchError::Command)?
            } else {
                argument.trim().to_owned()
            },
            kind: FriendRelationKind::Blocked,
            present: action == "blockadd",
        },
        "seefriend" => ClientCommand::FriendInspect {
            name: if argument.trim().is_empty() {
                selected_friend().map_err(DispatchError::Command)?
            } else {
                argument.trim().to_owned()
            },
        },
        "inspectguild" if !argument.trim().is_empty() => ClientCommand::GuildInspect {
            client_request_id: 1,
            target: argument.trim().to_owned(),
        },
        "nearbyprofile" => {
            let target = selected_nearby().map_err(DispatchError::Command)?;
            ClientCommand::FriendInspect { name: target.name }
        }
        "nearbyattributes" => {
            let target = selected_nearby().map_err(DispatchError::Command)?;
            ClientCommand::Team(TeamCommand::InspectAttributes {
                target: target.name,
            })
        }
        "nearbyequipment" => {
            let target = selected_nearby().map_err(DispatchError::Command)?;
            ClientCommand::Team(TeamCommand::InspectEquipment {
                target: target.name,
            })
        }
        "nearbyguild" => {
            let target = selected_nearby().map_err(DispatchError::Command)?;
            ClientCommand::GuildInspect {
                client_request_id: 1,
                target: target.name,
            }
        }
        "itemsplit" => {
            let from_slot = u8::try_from(index).map_err(|_| {
                DispatchError::Command(CommandError::InvalidIndex {
                    verb: action.into(),
                    value: index,
                })
            })?;
            let quantity = argument
                .trim()
                .parse::<u16>()
                .ok()
                .filter(|qty| *qty > 0)
                .ok_or_else(|| DispatchError::Command(invalid_argument()))?;
            let occupied: std::collections::HashSet<i64> =
                world.bag.iter().map(|item| item.i).collect();
            let to_slot = (0u8..200u8)
                .find(|slot| !occupied.contains(&i64::from(*slot)))
                .ok_or_else(|| DispatchError::Command(invalid_argument()))?;
            ClientCommand::SplitItem {
                from_slot,
                quantity,
                to_slot,
            }
        }
        "friendaccept" | "friendreject" => ClientCommand::FriendInvitationDecision {
            requester: argument.trim().to_owned(),
            accept: action == "friendaccept",
        },
        "taskreset" => {
            let task = selected_task().map_err(DispatchError::Command)?;
            ClientCommand::TaskCommand {
                task_id: task.id.clone(),
                kind: TaskCommandKind::Reset,
                expected_revision: task.revision,
            }
        }
        "abandon_task" if !argument.trim().is_empty() => {
            let task_id = argument.trim().to_owned();
            let expected_revision = world
                .quests
                .iter()
                .find(|q| q.id == task_id)
                .map_or(index, |q| q.revision);
            ClientCommand::TaskCommand {
                task_id,
                kind: TaskCommandKind::Reset,
                expected_revision,
            }
        }
        "taskhint" => ClientCommand::TaskCommand {
            task_id: String::new(),
            kind: TaskCommandKind::Hint,
            expected_revision: 0,
        },
        "tradereq" => {
            let target = selected_nearby().map_err(DispatchError::Command)?;
            let target_id = if target.id.trim().is_empty() {
                world
                    .entities
                    .iter()
                    .find(|entity| entity.kind == "player" && entity.name == target.name)
                    .map(|entity| entity.id.trim())
                    .filter(|target_id| !target_id.is_empty())
                    .ok_or_else(|| DispatchError::Command(invalid_argument()))?
                    .to_owned()
            } else {
                target.id
            };
            ClientCommand::TradeRequest { target_id }
        }
        "vendingview" => {
            let target = selected_nearby().map_err(DispatchError::Command)?;
            let target_id = if target.id.trim().is_empty() {
                world
                    .entities
                    .iter()
                    .find(|entity| entity.kind == "player" && entity.name == target.name)
                    .map(|entity| entity.id.trim())
                    .filter(|target_id| !target_id.is_empty())
                    .ok_or_else(|| DispatchError::Command(invalid_argument()))?
                    .to_owned()
            } else {
                target.id
            };
            ClientCommand::Vending {
                command: xlqy_core::VendingCommand::View,
                target_id,
                slot: 0,
                unit_price: 0,
                advertisement: String::new(),
            }
        }
        "tradeaccept" | "tradedecline" if !argument.trim().is_empty() => {
            ClientCommand::TradeInvitationDecision {
                partner_name: argument.trim().to_owned(),
                accept: action == "tradeaccept",
            }
        }
        "tradeadd" => ClientCommand::Trade {
            intent: TradeIntent::AddItem {
                bag_slot: argument
                    .trim()
                    .parse::<u8>()
                    .map_err(|_| DispatchError::Command(invalid_argument()))?,
                offer_slot: u8::try_from(index).map_err(|_| {
                    DispatchError::Command(CommandError::InvalidIndex {
                        verb: action.into(),
                        value: index,
                    })
                })?,
            },
        },
        "traderemove" => ClientCommand::Trade {
            intent: TradeIntent::RemoveItem {
                offer_slot: u8::try_from(index).map_err(|_| {
                    DispatchError::Command(CommandError::InvalidIndex {
                        verb: action.into(),
                        value: index,
                    })
                })?,
            },
        },
        "tradegold" => ClientCommand::Trade {
            intent: TradeIntent::SetGold {
                gold: argument
                    .trim()
                    .parse::<u64>()
                    .map_err(|_| DispatchError::Command(invalid_argument()))?,
            },
        },
        "guild-inspect" => ClientCommand::GuildInspect {
            client_request_id: guild_request_id(),
            target: argument.into(),
        },
        "guild-create" if !argument.is_empty() => ClientCommand::GuildCreate {
            client_request_id: guild_request_id(),
            expected_revision: world.guild.revision,
            name: argument.into(),
        },
        "guild-apply" if !argument.is_empty() => ClientCommand::GuildApply {
            client_request_id: guild_request_id(),
            expected_revision: world.guild.revision,
            officer: argument.into(),
        },
        "guild-invite" if !argument.is_empty() => ClientCommand::GuildInvite {
            client_request_id: guild_request_id(),
            expected_revision: world.guild.revision,
            target: argument.into(),
        },
        "guild-notice-publish" if !argument.is_empty() => ClientCommand::GuildPublishNotice {
            client_request_id: guild_request_id(),
            expected_revision: world.guild.revision,
            text: argument.into(),
        },
        "guild-notice-delete" => {
            let notice_id = world
                .guild
                .notices
                .get(usize::try_from(index).unwrap_or(usize::MAX))
                .map(|notice| notice.id)
                .ok_or_else(|| DispatchError::Command(invalid_argument()))?;
            ClientCommand::GuildDeleteNotice {
                client_request_id: guild_request_id(),
                expected_revision: world.guild.revision,
                notice_id,
            }
        }
        "guild-rank-assign" if !argument.is_empty() => ClientCommand::GuildAssignRank {
            client_request_id: guild_request_id(),
            expected_revision: world.guild.revision,
            target: selected_guild_member().map_err(DispatchError::Command)?,
            rank: argument.into(),
        },
        "guild-title-assign" if !argument.is_empty() => ClientCommand::GuildAssignTitle {
            client_request_id: guild_request_id(),
            expected_revision: world.guild.revision,
            target: selected_guild_member().map_err(DispatchError::Command)?,
            title: argument.into(),
        },
        "guild-member-kick" if !argument.is_empty() => ClientCommand::GuildKick {
            client_request_id: guild_request_id(),
            expected_revision: world.guild.revision,
            target: selected_guild_member().map_err(DispatchError::Command)?,
            reason: argument.into(),
        },
        "guild-leave" if !argument.is_empty() => ClientCommand::GuildLeave {
            client_request_id: guild_request_id(),
            expected_revision: world.guild.revision,
            reason: argument.into(),
        },
        "guild-master-transfer" if !argument.is_empty() => ClientCommand::GuildTransferMaster {
            client_request_id: guild_request_id(),
            expected_revision: world.guild.revision,
            target: selected_guild_member().map_err(DispatchError::Command)?,
            reason: argument.into(),
        },
        "guild-donate" => ClientCommand::GuildDonate {
            client_request_id: guild_request_id(),
            expected_revision: world.guild.revision,
            gold: argument
                .parse()
                .map_err(|_| DispatchError::Command(invalid_argument()))?,
        },
        "guild-dissolve" if !argument.is_empty() => ClientCommand::GuildDissolve {
            client_request_id: guild_request_id(),
            expected_revision: world.guild.revision,
            reason: argument.into(),
        },
        "guild-invitation-accept" | "guild-invitation-reject" if !argument.is_empty() => {
            let expected_revision = world
                .guild
                .pending_invitation
                .as_ref()
                .filter(|invitation| invitation.guild_name == argument)
                .map_or(world.guild.revision, |invitation| invitation.guild_revision);
            ClientCommand::GuildInvitationDecision {
                client_request_id: guild_request_id(),
                expected_revision,
                guild_name: argument.into(),
                decision: if action.ends_with("accept") {
                    GuildDecision::Accept
                } else {
                    GuildDecision::Reject
                },
            }
        }
        "guild-application-accept" | "guild-application-reject" if !argument.is_empty() => {
            ClientCommand::GuildApplicationDecision {
                client_request_id: guild_request_id(),
                expected_revision: world.guild.revision,
                applicant: argument.into(),
                decision: if action.ends_with("accept") {
                    GuildDecision::Accept
                } else {
                    GuildDecision::Reject
                },
            }
        }
        action if action.starts_with("guild-") => {
            return Err(DispatchError::Command(invalid_argument()))
        }
        "say" | "endtalk" | "dialogue-input" | "dialogue-cancel" => {
            xlqy_app::dialogue_response(world.convo.as_ref(), action, argument, index)
                .map_err(DispatchError::Command)?
        }
        _ => ClientCommand::try_from(ServerAction::Act {
            verb: action.into(),
            arg: argument.into(),
            idx: index,
        })
        .map_err(DispatchError::Command)?,
    };
    let payload = xlqy_wire::encode_client_command(&command);
    transport
        .send_flatbuffer(&payload)
        .map_err(DispatchError::Transport)?;
    Ok(DispatchOutcome::Typed)
}

#[cfg(test)]
#[path = "action_dispatch_tests.rs"]
mod tests;
