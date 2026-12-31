//! 帮派 commands with the same revision and target rules as the graphical
//! client's guild window; permissions are enforced by the server, whose
//! `GuildCommandResult` is shown as the outcome.

use xlqy_app::{ClientCommand, GuildDecision};
use xlqy_core::open_requests::guild_decision_id;

use super::GuildAction;
use crate::WebClient;

fn decision(accept: bool) -> GuildDecision {
    if accept {
        GuildDecision::Accept
    } else {
        GuildDecision::Reject
    }
}

fn required(text: String, missing: &str) -> Result<String, String> {
    let text = text.trim().to_owned();
    if text.is_empty() {
        return Err(missing.to_owned());
    }
    Ok(text)
}

impl WebClient {
    pub(super) fn guild_command(&mut self, action: GuildAction) -> Result<ClientCommand, String> {
        self.game.guild_request_id = self.game.guild_request_id.wrapping_add(1);
        let id = self.game.guild_request_id;
        let world = self.world().ok_or(xlqy_core::tr!("尚未进入游戏"))?;
        let guild = &world.guild;
        let revision = guild.revision;
        let member = |index: u32| {
            guild
                .members
                .get(index as usize)
                .map(|member| member.name.clone())
                .ok_or(xlqy_core::tr!("没有这名帮众").to_owned())
        };
        Ok(match action {
            GuildAction::InvitationDecision { guild_name, accept } => {
                let invitation = guild
                    .pending_invitations
                    .iter()
                    .find(|open| open.guild_name == guild_name)
                    .ok_or(xlqy_core::tr!("没有待处理的帮派邀请"))?;
                ClientCommand::GuildInvitationDecision {
                    client_request_id: guild_decision_id(id, &guild_name),
                    expected_revision: invitation.guild_revision,
                    guild_name,
                    decision: decision(accept),
                }
            }
            GuildAction::ApplicationDecision { applicant, accept } => {
                guild
                    .pending_applications
                    .iter()
                    .find(|open| open.applicant == applicant)
                    .ok_or(xlqy_core::tr!("没有这条入帮申请"))?;
                ClientCommand::GuildApplicationDecision {
                    client_request_id: guild_decision_id(id, &applicant),
                    expected_revision: revision,
                    applicant,
                    decision: decision(accept),
                }
            }
            GuildAction::Invite { name } => ClientCommand::GuildInvite {
                client_request_id: id,
                expected_revision: revision,
                target: required(name, xlqy_core::tr!("请填写对方名字"))?,
            },
            GuildAction::PublishNotice { text } => ClientCommand::GuildPublishNotice {
                client_request_id: id,
                expected_revision: revision,
                text: required(text, xlqy_core::tr!("请填写公告内容"))?,
            },
            GuildAction::DeleteNotice { notice } => ClientCommand::GuildDeleteNotice {
                client_request_id: id,
                expected_revision: revision,
                notice_id: guild
                    .notices
                    .get(notice as usize)
                    .map(|row| row.id)
                    .ok_or(xlqy_core::tr!("没有这条公告"))?,
            },
            GuildAction::AssignRank {
                member: index,
                rank,
            } => ClientCommand::GuildAssignRank {
                client_request_id: id,
                expected_revision: revision,
                target: member(index)?,
                rank: required(rank, xlqy_core::tr!("请填写职位"))?,
            },
            GuildAction::AssignTitle {
                member: index,
                title,
            } => ClientCommand::GuildAssignTitle {
                client_request_id: id,
                expected_revision: revision,
                target: member(index)?,
                title: required(title, xlqy_core::tr!("请填写称号"))?,
            },
            GuildAction::Kick {
                member: index,
                reason,
            } => ClientCommand::GuildKick {
                client_request_id: id,
                expected_revision: revision,
                target: member(index)?,
                reason: required(reason, xlqy_core::tr!("请填写原因"))?,
            },
            GuildAction::Leave { reason } => ClientCommand::GuildLeave {
                client_request_id: id,
                expected_revision: revision,
                reason: required(reason, xlqy_core::tr!("请填写原因"))?,
            },
            GuildAction::TransferMaster {
                member: index,
                reason,
            } => ClientCommand::GuildTransferMaster {
                client_request_id: id,
                expected_revision: revision,
                target: member(index)?,
                reason: required(reason, xlqy_core::tr!("请填写原因"))?,
            },
            GuildAction::Donate { gold } if gold > 0 => ClientCommand::GuildDonate {
                client_request_id: id,
                expected_revision: revision,
                gold,
            },
            GuildAction::Donate { .. } => return Err("请填写交纳的金钱".into()),
        })
    }
}
