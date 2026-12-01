//! 邮箱: the server's mailbox status as a client model. Rewards of the
//! activity dungeons arrive as mail attachments and wait to be claimed. The
//! server owns every rule; clients show the last status and send requests.
//! `xlqy_wire::mailbox` converts the `mailbox.fbs` frames.

/// What a request asks the server to do (`MailboxAction` wire values).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MailboxAction {
    Status,
    /// Mark this mail read.
    Read(u64),
    /// Claim this mail's attachments.
    Claim(u64),
    /// 一键领取.
    ClaimAll,
    /// 删除已读 (read mails with nothing left to claim).
    DeleteRead,
}

impl MailboxAction {
    pub fn wire_value(&self) -> u8 {
        match self {
            Self::Status => 0,
            Self::Read(_) => 1,
            Self::Claim(_) => 2,
            Self::ClaimAll => 3,
            Self::DeleteRead => 4,
        }
    }

    pub fn mail_id(&self) -> u64 {
        match self {
            Self::Read(id) | Self::Claim(id) => *id,
            _ => 0,
        }
    }
}

/// `MailboxResult` wire values.
pub const RESULT_OK: u8 = 0;
pub const RESULT_CLAIMED: u8 = 1;
pub const RESULT_FAILED: u8 = 4;

/// `MailRewardKind` wire values.
pub const REWARD_ITEM: u8 = 0;
pub const REWARD_GOLD: u8 = 1;
pub const REWARD_NUMEN: u8 = 2;
pub const REWARD_YUANBAO: u8 = 3;
pub const REWARD_RANDOM_GEM: u8 = 4;
pub const REWARD_TITLE: u8 = 5;

/// One attachment: `name` × `count`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MailReward {
    pub kind: u8,
    pub name: String,
    pub count: u64,
}

impl MailReward {
    /// `坐骑灵羽×4`, `称号「…」`.
    pub fn label(&self) -> String {
        if self.kind == REWARD_TITLE {
            format!("「{}」", self.name)
        } else {
            format!("{}×{}", self.name, self.count)
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MailRow {
    pub id: u64,
    pub title: String,
    pub body: String,
    pub sender: String,
    /// Unix milliseconds when it arrived.
    pub sent_ms: i64,
    pub read: bool,
    /// The attachments were claimed (or there never were any).
    pub claimed: bool,
    pub rewards: Vec<MailReward>,
}

impl MailRow {
    /// Attachments still waiting to be claimed.
    pub fn claimable(&self) -> bool {
        !self.claimed && !self.rewards.is_empty()
    }
}

/// The complete 邮箱 status (`S2cMailboxStatus`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MailboxStatus {
    pub result: u8,
    pub message: String,
    pub unclaimed: u16,
    pub unread: u16,
    /// Newest first.
    pub mails: Vec<MailRow>,
}

impl MailboxStatus {
    /// The HUD mailbox button blinks while rewards wait or mail is unread.
    pub fn attention(&self) -> bool {
        self.unclaimed > 0 || self.unread > 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actions_carry_their_wire_value_and_mail_id() {
        // Arrange
        let actions = [
            MailboxAction::Status,
            MailboxAction::Read(7),
            MailboxAction::Claim(9),
            MailboxAction::ClaimAll,
            MailboxAction::DeleteRead,
        ];

        // Act
        let wire: Vec<(u8, u64)> = actions.iter().map(|a| (a.wire_value(), a.mail_id())).collect();

        // Assert
        assert_eq!(wire, [(0, 0), (1, 7), (2, 9), (3, 0), (4, 0)]);
    }

    #[test]
    fn attention_follows_unclaimed_or_unread_mail() {
        // Arrange
        let quiet = MailboxStatus::default();
        let unread = MailboxStatus { unread: 1, ..MailboxStatus::default() };
        let reward = MailboxStatus { unclaimed: 2, ..MailboxStatus::default() };

        // Act
        let flags = [quiet.attention(), unread.attention(), reward.attention()];

        // Assert
        assert_eq!(flags, [false, true, true]);
    }
}
