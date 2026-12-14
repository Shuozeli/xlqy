//! The legacy `ServerAction::Act { verb, arg, idx }` verbs: stat
//! allocation, bag moves, team, friend, trade and item commands.
use xlqy_core::{EquipSlot, TradeAct};

use super::from_ui_args::{argument_index, index, stat};
use super::{ClientCommand, CommandError, FriendRelationKind, TaskCommandKind, TeamCommand};

pub(super) fn verb_command(
    verb: String,
    arg: String,
    idx: u64,
) -> Result<ClientCommand, CommandError> {
    match verb.as_str() {
        "alloc" => Ok(ClientCommand::AllocateStat {
            stat: stat(&verb, &arg)?,
            // Compatibility with the old renderer, whose single-click
            // allocation used index zero to mean one point.
            points: if idx == 0 { 1 } else { index(&verb, idx)? },
        }),
        "equip" => Ok(ClientCommand::Equip {
            bag_slot: index(&verb, idx)?,
        }),
        "unequip" => {
            let raw = index(&verb, idx)?;
            let equip_slot =
                EquipSlot::from_idx(u32::from(raw)).ok_or_else(|| CommandError::InvalidIndex {
                    verb: verb.clone(),
                    value: idx,
                })?;
            Ok(ClientCommand::Unequip { equip_slot })
        }
        "movebag" => Ok(ClientCommand::MoveBagItem {
            from: argument_index(&verb, &arg)?,
            to: index(&verb, idx)?,
        }),
        "movetocraft" => Ok(ClientCommand::MoveItem {
            from_container: 1,
            from: argument_index(&verb, &arg)?,
            to_container: 4,
            to: index(&verb, idx)?,
        }),
        "movefromcraft" => Ok(ClientCommand::MoveItem {
            from_container: 4,
            from: argument_index(&verb, &arg)?,
            to_container: 1,
            to: index(&verb, idx)?,
        }),
        "movecraft" => Ok(ClientCommand::MoveItem {
            from_container: 4,
            from: argument_index(&verb, &arg)?,
            to_container: 4,
            to: index(&verb, idx)?,
        }),
        "movefromcursor" => Ok(ClientCommand::MoveItem {
            from_container: 5,
            from: 0,
            to_container: 1,
            to: index(&verb, idx)?,
        }),
        "movecursortocraft" => Ok(ClientCommand::MoveItem {
            from_container: 5,
            from: 0,
            to_container: 4,
            to: index(&verb, idx)?,
        }),
        "sortbag" => Ok(ClientCommand::SortBag),
        "drop" => Ok(ClientCommand::DropItem {
            bag_slot: index(&verb, idx)?,
            quantity: arg
                .parse::<u16>()
                .map_err(|_| CommandError::InvalidArgument {
                    verb: verb.clone(),
                    value: arg.clone(),
                })?,
        }),
        "use" => Ok(ClientCommand::UseBagItem {
            bag_slot: index(&verb, idx)?,
        }),
        // 批量使用 input box. A number past the wire range means "all of it".
        "itemusemany" => Ok(ClientCommand::UseBagItems {
            bag_slot: index(&verb, idx)?,
            quantity: arg
                .trim()
                .parse::<u32>()
                .ok()
                .filter(|quantity| *quantity > 0)
                .map(|quantity| u16::try_from(quantity).unwrap_or(u16::MAX))
                .ok_or_else(|| CommandError::InvalidArgument {
                    verb: verb.clone(),
                    value: arg.clone(),
                })?,
        }),
        "portrait" => {
            let portrait = index(&verb, idx)?;
            if portrait > 50 {
                return Err(CommandError::InvalidIndex { verb, value: idx });
            }
            Ok(ClientCommand::SetPortrait { index: portrait })
        }
        // The source HUD's single 复活 action is the free return-city
        // choice. Paid/on-site and item revival remain separate typed
        // server methods and must not be inferred by this button.
        "revive" if idx == 0 && arg.is_empty() => Ok(ClientCommand::Revive { method: 0 }),
        "upskill" if !arg.is_empty() => Ok(ClientCommand::UpgradeSkill { skill_id: arg }),
        "clearquickskill" if !arg.is_empty() => {
            Ok(ClientCommand::ClearQuickSkill { skill_id: arg })
        }
        "assignskill" if !arg.is_empty() => Ok(ClientCommand::AssignQuickSkill {
            skill_id: arg,
            slot: index(&verb, idx)?,
        }),
        "attack" if !arg.is_empty() => Ok(ClientCommand::Attack { target_id: arg }),
        "pickup" if !arg.is_empty() => Ok(ClientCommand::Pickup { drop_id: arg }),
        // Target selection belongs to the world-aware dispatcher. Keeping
        // it out of this context-free adapter prevents an accidental
        // target-required cast with an empty target id.
        "upskill" | "assignskill" | "attack" | "pickup" | "cast" => {
            Err(CommandError::InvalidArgument { verb, value: arg })
        }
        "tradelock" => Ok(ClientCommand::Trade {
            intent: TradeAct::Lock.into(),
        }),
        "tradeunlock" => Ok(ClientCommand::Trade {
            intent: TradeAct::Unlock.into(),
        }),
        "tradeok" => Ok(ClientCommand::Trade {
            intent: TradeAct::Confirm.into(),
        }),
        "tradecancel" => Ok(ClientCommand::Trade {
            intent: TradeAct::Cancel.into(),
        }),
        "newteam" => Ok(ClientCommand::Team(TeamCommand::Create)),
        "leaveteam" => Ok(ClientCommand::Team(TeamCommand::Leave)),
        "teaminvite" if !arg.is_empty() => {
            Ok(ClientCommand::Team(TeamCommand::Invite { target: arg }))
        }
        "teamaccept" if !arg.is_empty() => {
            Ok(ClientCommand::Team(TeamCommand::Accept { leader: arg }))
        }
        "teamreject" if !arg.is_empty() => {
            Ok(ClientCommand::Team(TeamCommand::Reject { leader: arg }))
        }
        "teamapply" if !arg.is_empty() => {
            Ok(ClientCommand::Team(TeamCommand::Apply { leader: arg }))
        }
        "teamapplicationaccept" if !arg.is_empty() => {
            Ok(ClientCommand::Team(TeamCommand::AcceptApplication {
                applicant: arg,
            }))
        }
        "teamapplicationreject" if !arg.is_empty() => {
            Ok(ClientCommand::Team(TeamCommand::RejectApplication {
                applicant: arg,
            }))
        }
        "kick" if !arg.is_empty() => Ok(ClientCommand::Team(TeamCommand::Kick { target: arg })),
        "transferleader" if !arg.is_empty() => {
            Ok(ClientCommand::Team(TeamCommand::TransferLeader {
                target: arg,
            }))
        }
        "teamexpmode" if idx <= 1 => Ok(ClientCommand::Team(TeamCommand::SetExpMode {
            mode: index(&verb, idx)?,
        })),
        "teamitemmode" if idx <= 2 => Ok(ClientCommand::Team(TeamCommand::SetItemMode {
            mode: index(&verb, idx)?,
        })),
        "teaminspectattributes" if !arg.is_empty() => {
            Ok(ClientCommand::Team(TeamCommand::InspectAttributes {
                target: arg,
            }))
        }
        "teamlocate" if !arg.is_empty() => {
            Ok(ClientCommand::Team(TeamCommand::InspectCoordinates {
                target: arg,
            }))
        }
        "teaminspectequipment" if !arg.is_empty() => {
            Ok(ClientCommand::Team(TeamCommand::InspectEquipment {
                target: arg,
            }))
        }
        "friendadd" if !arg.is_empty() => Ok(ClientCommand::FriendAdd { name: arg }),
        "frienddel" if !arg.is_empty() => Ok(ClientCommand::FriendRemove { name: arg }),
        "enemyadd" | "enemydel" if !arg.is_empty() => Ok(ClientCommand::FriendRelationSet {
            name: arg,
            kind: FriendRelationKind::Enemy,
            present: verb == "enemyadd",
        }),
        "blockadd" | "blockdel" if !arg.is_empty() => Ok(ClientCommand::FriendRelationSet {
            name: arg,
            kind: FriendRelationKind::Blocked,
            present: verb == "blockadd",
        }),
        "seefriend" if !arg.is_empty() => Ok(ClientCommand::FriendInspect { name: arg }),
        "inspectguild" if !arg.is_empty() => Ok(ClientCommand::GuildInspect {
            client_request_id: 1,
            target: arg,
        }),
        "itembind" => Ok(ClientCommand::ItemCommand {
            command: 1,
            container: 0,
            slot: index(&verb, idx)?,
            value: String::new(),
        }),
        "itemdestroy" => Ok(ClientCommand::ItemCommand {
            command: 6,
            container: 0,
            slot: index(&verb, idx)?,
            value: String::new(),
        }),
        "itemrenamepet" if !arg.is_empty() => Ok(ClientCommand::ItemCommand {
            command: 2,
            container: 0,
            slot: index(&verb, idx)?,
            value: arg,
        }),
        // An empty 加锁 password permanently removes the lock
        // (RecvLockItem, GameMain.cpp:11486-11494).
        "itemlock" => Ok(ClientCommand::ItemCommand {
            command: 3,
            container: 0,
            slot: 0,
            value: arg,
        }),
        "itemunlock" if !arg.is_empty() => Ok(ClientCommand::ItemCommand {
            command: 4,
            container: 0,
            slot: 0,
            value: arg,
        }),
        "friendaccept" | "friendreject" if !arg.is_empty() => {
            Ok(ClientCommand::FriendInvitationDecision {
                requester: arg,
                accept: verb == "friendaccept",
            })
        }
        "tradereq" if !arg.is_empty() => Ok(ClientCommand::TradeRequest { target_id: arg }),
        "tradeaccept" | "tradedecline" if !arg.is_empty() => {
            Ok(ClientCommand::TradeInvitationDecision {
                partner_name: arg,
                accept: verb == "tradeaccept",
            })
        }
        "abandon_task" if !arg.trim().is_empty() => Ok(ClientCommand::TaskCommand {
            task_id: arg.trim().to_owned(),
            kind: TaskCommandKind::Reset,
            expected_revision: idx,
        }),
        _ => Err(CommandError::UnsupportedAction { verb }),
    }
}
