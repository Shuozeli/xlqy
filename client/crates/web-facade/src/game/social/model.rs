/// A 好友 / 队伍 / 帮派 / 交易 intent of the text client.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SocialAction {
    FriendAdd {
        name: String,
    },
    FriendRemove {
        name: String,
    },
    /// Answer the pending friend request.
    FriendDecision {
        accept: bool,
    },
    TeamCreate,
    TeamInvite {
        name: String,
    },
    /// Answer the pending team invitation.
    TeamDecision {
        accept: bool,
    },
    /// Answer the pending team application (leader).
    TeamApplicationDecision {
        accept: bool,
    },
    TeamLeave,
    TeamKick {
        member: u32,
    },
    TeamTransfer {
        member: u32,
    },
    Guild(GuildAction),
    Trade(TradeAction),
}

/// 帮派 actions; `member` / `notice` / `application` are row indices.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GuildAction {
    InvitationDecision { accept: bool },
    ApplicationDecision { application: u32, accept: bool },
    Invite { name: String },
    PublishNotice { text: String },
    DeleteNotice { notice: u32 },
    AssignRank { member: u32, rank: String },
    AssignTitle { member: u32, title: String },
    Kick { member: u32, reason: String },
    Leave { reason: String },
    TransferMaster { member: u32, reason: String },
    Donate { gold: u64 },
}

/// 交易 actions; `player` indexes 附近玩家.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TradeAction {
    Request { player: u32 },
    Decision { accept: bool },
    OfferItem { bag_slot: u32 },
    RemoveItem { offer_slot: u32 },
    Gold { gold: u64 },
    Lock,
    Unlock,
    Confirm,
    Cancel,
}
