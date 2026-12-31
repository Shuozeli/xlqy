use crate::mailbox::MailboxStatus;

/// 邮箱 window intents and the server status frames that feed it. Opening
/// and closing use the generic `UiEvent::{Toggle,Open,Close}Window`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MailboxEvent {
    /// An `S2cMailboxStatus`: the answer to a request, or a push on login
    /// and whenever a mail arrives.
    Status(Box<MailboxStatus>),
    /// A mail row was clicked: show it, and mark it read when it is unread.
    Select(u64),
    /// 领取 of one mail's attachments.
    Claim(u64),
    /// 一键领取.
    ClaimAll,
    /// 删除已读.
    DeleteRead,
    /// 兑换礼包码: the 活动大使 asks for the code.
    GiftCode,
    /// Show this page of the mail list (‹ ›).
    Page(usize),
    /// The session changed: forget the previous character's mailbox.
    Reset,
}
