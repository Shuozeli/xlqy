use crate::mailbox::{MailRow, RESULT_CLAIMED, RESULT_FAILED};
use crate::{UiModel, WindowId};

/// Mail rows one list page shows.
pub const PAGE_ROWS: usize = 7;

/// How the window colours the last result line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NoticeTone {
    #[default]
    Info,
    /// Attachments were granted.
    Success,
    /// The grant failed; the mail stays.
    Failure,
}

/// One row of the mail list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MailListRow {
    pub id: u64,
    pub title: String,
    /// `MM-DD HH:MM` (UTC+8) of arrival.
    pub time: String,
    pub unread: bool,
    pub claimable: bool,
    pub selected: bool,
}

/// The selected mail on the right of the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MailDetail {
    pub id: u64,
    pub title: String,
    pub body: String,
    pub sender: String,
    pub time: String,
    /// `MailReward::label` of each attachment.
    pub rewards: Vec<String>,
    /// The attachments still wait (领取 is offered).
    pub claimable: bool,
}

/// The 邮箱 window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MailboxView {
    /// The first status has arrived.
    pub loaded: bool,
    /// Rows of the current page, newest first.
    pub rows: Vec<MailListRow>,
    pub page: usize,
    pub pages: usize,
    pub total: usize,
    pub detail: Option<MailDetail>,
    pub notice: String,
    pub notice_tone: NoticeTone,
    pub unclaimed: u16,
    pub unread: u16,
    /// 一键领取 has something to claim.
    pub can_claim_all: bool,
    /// 删除已读 has something to delete (read, nothing left to claim).
    pub can_delete_read: bool,
}

/// The HUD 邮箱 button.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MailboxHud {
    /// "Has mail": rewards wait or mail is unread (full icon, blinking).
    pub attention: bool,
    /// The red badge: waiting rewards, or unread mails when none wait.
    pub badge: u16,
    /// The window is open (the button shows pressed).
    pub open: bool,
}

/// `MM-DD HH:MM` (UTC+8) of a mail's Unix-millisecond arrival time.
pub fn mail_time_text(sent_ms: i64) -> String {
    crate::player_log::log_time_text(u64::try_from(sent_ms).unwrap_or(0))
}

pub fn hud_button(model: &UiModel) -> MailboxHud {
    let status = model.mailbox.status.as_ref();
    let unclaimed = status.map_or(0, |status| status.unclaimed);
    let unread = status.map_or(0, |status| status.unread);
    MailboxHud {
        attention: model.mailbox.attention(),
        badge: if unclaimed > 0 { unclaimed } else { unread },
        open: model.is_open(WindowId::Mailbox),
    }
}

fn detail(mail: &MailRow) -> MailDetail {
    MailDetail {
        id: mail.id,
        title: mail.title.clone(),
        body: mail.body.clone(),
        sender: mail.sender.clone(),
        time: mail_time_text(mail.sent_ms),
        rewards: mail.rewards.iter().map(|reward| reward.label()).collect(),
        claimable: mail.claimable(),
    }
}

fn tone(result: u8) -> NoticeTone {
    match result {
        RESULT_CLAIMED => NoticeTone::Success,
        RESULT_FAILED => NoticeTone::Failure,
        _ => NoticeTone::Info,
    }
}

pub fn project(model: &UiModel) -> MailboxView {
    let state = &model.mailbox;
    let mails = state.mails();
    let page = state.page.min(state.page_count() - 1);
    let rows = mails
        .iter()
        .skip(page * PAGE_ROWS)
        .take(PAGE_ROWS)
        .map(|mail| MailListRow {
            id: mail.id,
            title: mail.title.clone(),
            time: mail_time_text(mail.sent_ms),
            unread: !mail.read,
            claimable: mail.claimable(),
            selected: state.selected == Some(mail.id),
        })
        .collect();
    let status = state.status.as_ref();
    MailboxView {
        loaded: status.is_some(),
        rows,
        page,
        pages: state.page_count(),
        total: mails.len(),
        detail: state.selected.and_then(|id| state.mail(id)).map(detail),
        notice: state.notice.clone(),
        notice_tone: tone(state.notice_result),
        unclaimed: status.map_or(0, |status| status.unclaimed),
        unread: status.map_or(0, |status| status.unread),
        can_claim_all: mails.iter().any(MailRow::claimable),
        can_delete_read: mails.iter().any(|mail| mail.read && !mail.claimable()),
    }
}
