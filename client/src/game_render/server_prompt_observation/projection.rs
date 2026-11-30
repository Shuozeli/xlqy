use super::model::Report;
use crate::ui::ServerPromptView;

pub(in crate::game_render) fn report(prompt: &ServerPromptView) -> Report<'_> {
    match prompt {
        ServerPromptView::TeamInvitation { leader } => Report::TeamInvitation { actor: leader },
        ServerPromptView::TeamApplication { applicant } => {
            Report::TeamApplication { actor: applicant }
        }
        ServerPromptView::FriendInvitation { requester } => {
            Report::FriendInvitation { actor: requester }
        }
        ServerPromptView::TradeInvitation { requester_name } => Report::TradeInvitation {
            actor: requester_name,
        },
        ServerPromptView::GuildInvitation {
            guild_name,
            inviter,
        } => Report::GuildInvitation {
            guild_name,
            actor: inviter,
        },
        ServerPromptView::GuildApplication { applicant } => {
            Report::GuildApplication { actor: applicant }
        }
    }
}
