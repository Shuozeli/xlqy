use crate::ui::{GuildAct, GuildView, ServerPromptView, UiEvent};

pub const ACTIONS: [(&str, GuildAct); 8] = [
    ("发布公告", GuildAct::PublishNotice),
    ("删除公告", GuildAct::DeleteNotice),
    ("任命职位", GuildAct::AssignRank),
    ("修改称号", GuildAct::AssignTitle),
    ("开除帮众", GuildAct::KickMember),
    ("退出帮派", GuildAct::Leave),
    ("帮主传位", GuildAct::TransferMaster),
    ("交纳帮费", GuildAct::Donate),
];

pub fn summary(data: &GuildView) -> [String; 7] {
    [
        data.name.clone(),
        data.master.clone(),
        data.level.to_string(),
        format!("{}/{}", data.exp, data.level.pow(3) * 10),
        data.fame.to_string(),
        data.money.to_string(),
        format!("{}/{}", data.member_count, data.level * 10),
    ]
}

pub fn prompt(prompt: &ServerPromptView) -> (String, UiEvent, UiEvent) {
    match prompt {
        ServerPromptView::TeamInvitation { leader } => (
            xlqy_core::tr!(fmt "{leader}邀请你加入他的队伍，同意吗？"),
            UiEvent::TeamInvitationDecision {
                leader: leader.clone(),
                accept: true,
            },
            UiEvent::TeamInvitationDecision {
                leader: leader.clone(),
                accept: false,
            },
        ),
        ServerPromptView::TeamApplication { applicant } => (
            xlqy_core::tr!(fmt "{applicant}申请加入你的队伍，同意吗？"),
            UiEvent::TeamApplicationDecision {
                applicant: applicant.clone(),
                accept: true,
            },
            UiEvent::TeamApplicationDecision {
                applicant: applicant.clone(),
                accept: false,
            },
        ),
        ServerPromptView::FriendInvitation { requester } => (
            xlqy_core::tr!(fmt "{requester}想添加你为好友，同意吗？"),
            UiEvent::FriendInvitationDecision {
                requester: requester.clone(),
                accept: true,
            },
            UiEvent::FriendInvitationDecision {
                requester: requester.clone(),
                accept: false,
            },
        ),
        ServerPromptView::TradeInvitation { requester_name } => (
            xlqy_core::tr!(fmt "{requester_name}希望和你进行交易，同意吗？"),
            UiEvent::TradeInvitationDecision {
                partner_name: requester_name.clone(),
                accept: true,
            },
            UiEvent::TradeInvitationDecision {
                partner_name: requester_name.clone(),
                accept: false,
            },
        ),
        ServerPromptView::GuildInvitation {
            guild_name,
            inviter,
        } => (
            xlqy_core::tr!(fmt "{inviter}邀请你加入他的帮派，同意吗？"),
            UiEvent::GuildInvitationDecision {
                guild_name: guild_name.clone(),
                accept: true,
            },
            UiEvent::GuildInvitationDecision {
                guild_name: guild_name.clone(),
                accept: false,
            },
        ),
        ServerPromptView::GuildApplication { applicant } => (
            xlqy_core::tr!(fmt "{applicant}想加入你的帮派，同意吗？"),
            UiEvent::GuildApplicationDecision {
                applicant: applicant.clone(),
                accept: true,
            },
            UiEvent::GuildApplicationDecision {
                applicant: applicant.clone(),
                accept: false,
            },
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_source_action_has_a_typed_intent() {
        assert_eq!(ACTIONS.len(), 8);
        assert!(ACTIONS.iter().all(|(label, _)| !label.is_empty()));
    }

    #[test]
    fn source_team_application_prompt_uses_the_applicant_identity() {
        // Arrange
        let prompt = ServerPromptView::TeamApplication {
            applicant: "申请人甲".into(),
        };

        // Act
        let (text, accept, reject) = super::prompt(&prompt);

        // Assert
        assert_eq!(text, "申请人甲申请加入你的队伍，同意吗？");
        assert!(matches!(
            accept,
            UiEvent::TeamApplicationDecision {
                ref applicant,
                accept: true,
            } if applicant == "申请人甲"
        ));
        assert!(matches!(
            reject,
            UiEvent::TeamApplicationDecision {
                ref applicant,
                accept: false,
            } if applicant == "申请人甲"
        ));
    }
}
