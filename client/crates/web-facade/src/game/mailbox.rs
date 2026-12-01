//! 邮箱: requests and the server's status frames. The server owns every
//! rule and answers each request with one complete status; it also pushes
//! the status on login and whenever a mail arrives, so the HUD button knows
//! about new mail without asking. The page shows the newest status.

use xlqy_core::mailbox::{MailboxAction, MailboxStatus};

use crate::WebClient;

/// Largest mail id a JS number carries exactly (2^53).
const MAX_JS_ID: f64 = 9_007_199_254_740_992.0;

/// A mail id from the page (a JS number): a whole number in 1..=2^53, else
/// `None` (nothing is sent for it).
pub fn mail_id_from_js(id: f64) -> Option<u64> {
    (id.is_finite() && id >= 1.0 && id <= MAX_JS_ID && id.fract() == 0.0).then_some(id as u64)
}

/// What the page knows about the 邮箱.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MailboxState {
    pub(crate) status: Option<MailboxStatus>,
    /// A request is in flight (领取 / 删除 stay disabled until the answer).
    pub(crate) pending: bool,
}

impl MailboxState {
    pub fn status(&self) -> Option<&MailboxStatus> {
        self.status.as_ref()
    }

    pub fn pending(&self) -> bool {
        self.pending
    }
}

impl WebClient {
    /// Send one 邮箱 request. 查看 and 已读 always go out; 领取, 一键领取
    /// and 删除已读 wait for the answer of the request in flight.
    pub(crate) fn mailbox_action(&mut self, action: MailboxAction) {
        let changes = matches!(
            action,
            MailboxAction::Claim(_) | MailboxAction::ClaimAll | MailboxAction::DeleteRead
        );
        if self.game.mailbox.pending && changes {
            return;
        }
        if matches!(action, MailboxAction::Read(0) | MailboxAction::Claim(0)) {
            return;
        }
        self.game.mailbox.pending = true;
        self.outbox
            .push_back(xlqy_wire::encode_mailbox_request(&action));
        self.revision = self.revision.wrapping_add(1);
    }

    /// A 邮箱 status frame, answered or pushed (`frame` is size-prefixed).
    pub(crate) fn receive_mailbox_frame(&mut self, frame: &[u8]) {
        let Some(status) = xlqy_wire::decode_mailbox_frame(frame) else {
            self.rejected_frames += 1;
            return;
        };
        if !status.message.is_empty() {
            self.game.notice(status.message.clone());
        }
        self.game.mailbox.status = Some(status);
        self.game.mailbox.pending = false;
        self.revision = self.revision.wrapping_add(1);
    }
}
