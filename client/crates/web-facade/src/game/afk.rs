//! 挂机 page (每日委托 / 离线挂机): requests and the server's status
//! frames. The server owns every rule; the page shows the newest status it
//! received (answers and pushes alike).

use xlqy_core::afk::{AfkAction, AfkRequest, AfkStatus};

use crate::WebClient;

/// 挂机 intents from the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfkIntent {
    /// The 挂机 page is shown: ask for the current status.
    Open,
    Offline(bool),
}

/// What the page knows about 挂机.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AfkState {
    pub(crate) status: Option<AfkStatus>,
    /// A request is in flight (buttons stay disabled until the answer).
    pub(crate) pending: bool,
}

impl AfkState {
    pub fn status(&self) -> Option<&AfkStatus> {
        self.status.as_ref()
    }

    pub fn pending(&self) -> bool {
        self.pending
    }
}

impl WebClient {
    pub(crate) fn afk_action(&mut self, intent: AfkIntent) {
        if self.game.afk.pending && intent != AfkIntent::Open {
            return;
        }
        let request = match intent {
            AfkIntent::Open => AfkRequest::new(AfkAction::Status),
            AfkIntent::Offline(enabled) => AfkRequest::offline(enabled),
        };
        self.game.afk.pending = true;
        self.outbox
            .push_back(xlqy_wire::encode_afk_request(request));
        self.revision = self.revision.wrapping_add(1);
    }

    /// A 挂机 status frame (`frame` is size-prefixed).
    pub(crate) fn receive_afk_frame(&mut self, frame: &[u8]) {
        let Some(status) = xlqy_wire::decode_afk_frame(frame) else {
            self.rejected_frames += 1;
            return;
        };
        if !status.message.is_empty() {
            self.game.notice(status.message.clone());
        }
        self.game.afk.status = Some(status);
        self.game.afk.pending = false;
        self.revision = self.revision.wrapping_add(1);
    }
}
