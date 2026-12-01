use crate::mailbox::{MailRow, MailboxAction, MailboxStatus};

use super::PAGE_ROWS;

/// Client-local 邮箱 state: the server's last complete status plus what the
/// window shows of it. Whether the window is open lives in `UiModel::windows`
/// (`WindowId::Mailbox`) like every other window.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MailboxState {
    /// The last `S2cMailboxStatus`; `None` until the first one arrives.
    pub status: Option<MailboxStatus>,
    /// The mail shown on the right (`MailRow::id`).
    pub selected: Option<u64>,
    /// The mail-list page shown ([`PAGE_ROWS`] mails each).
    pub page: usize,
    /// The last non-empty result line (`S2cMailboxStatus::message`) and its
    /// `MailboxResult`; cleared when the window opens.
    pub notice: String,
    pub notice_result: u8,
}

impl MailboxState {
    /// Store a complete status. The selection survives only while its mail
    /// does, the page stays in range and an empty message keeps the last
    /// result line (pushes carry none).
    pub fn apply(&mut self, status: MailboxStatus) {
        if !status.message.is_empty() {
            self.notice = status.message.clone();
            self.notice_result = status.result;
        }
        if self
            .selected
            .is_some_and(|id| !status.mails.iter().any(|mail| mail.id == id))
        {
            self.selected = None;
        }
        self.status = Some(status);
        self.page = self.page.min(self.page_count() - 1);
    }

    pub fn mails(&self) -> &[MailRow] {
        self.status.as_ref().map_or(&[], |status| status.mails.as_slice())
    }

    pub fn mail(&self, id: u64) -> Option<&MailRow> {
        self.mails().iter().find(|mail| mail.id == id)
    }

    /// Pages of the mail list; an empty list still has one.
    pub fn page_count(&self) -> usize {
        self.mails().len().div_ceil(PAGE_ROWS).max(1)
    }

    pub fn set_page(&mut self, page: usize) {
        self.page = page.min(self.page_count() - 1);
    }

    /// Show mail `id`; an unread one is marked read on the server.
    pub fn select(&mut self, id: u64) -> Option<MailboxAction> {
        let unread = !self.mail(id)?.read;
        self.selected = Some(id);
        unread.then_some(MailboxAction::Read(id))
    }

    /// The HUD button blinks while rewards wait or mail is unread.
    pub fn attention(&self) -> bool {
        self.status.as_ref().is_some_and(MailboxStatus::attention)
    }
}
