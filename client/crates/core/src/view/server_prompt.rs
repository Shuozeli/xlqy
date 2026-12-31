//! What the server asks the player to answer.

/// Server-owned prompts use the source client's global MessageTip surface.
/// They are deliberately independent from whether the related domain window
/// (for example the guild panel) is open.
#[derive(Clone, PartialEq, Debug)]
pub enum ServerPromptView {
    TeamInvitation { leader: String },
    TeamApplication { applicant: String },
    FriendInvitation { requester: String },
    TradeInvitation { requester_name: String },
    GuildInvitation { guild_name: String, inviter: String },
    GuildApplication { applicant: String },
}
