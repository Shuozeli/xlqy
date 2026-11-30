//! 福利 page: status/claim requests and the server's status frames. The
//! server owns every rule; the page shows the newest status it received.

use xlqy_core::welfare::{WelfareAction, WelfareStatus};

use crate::WebClient;

/// 福利 intents from the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WelfareIntent {
    /// The 福利 tab is shown: ask for the current status.
    Open,
    ClaimChest(u8),
    SignIn,
    /// 周活跃 chest tier (0..2 = 300/500/700).
    ClaimWeekly(u8),
    /// 赛季 level (1..50); 0 = every claimable level.
    ClaimSeason(u8),
    /// 成就 id.
    ClaimAchievement(String),
    /// Header 活动 shortcut: open the 活动大使 menu at this page. Answered
    /// with a dialogue node (a refusal with a status), so it neither waits on
    /// nor blocks the claim buttons.
    OpenAmbassador(String),
}

/// What the page knows about 福利.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WelfareState {
    pub(crate) status: Option<WelfareStatus>,
    /// A request is in flight (buttons stay disabled until the answer).
    pub(crate) pending: bool,
}

impl WelfareState {
    pub fn status(&self) -> Option<&WelfareStatus> {
        self.status.as_ref()
    }

    pub fn pending(&self) -> bool {
        self.pending
    }
}

impl WebClient {
    pub(crate) fn welfare_action(&mut self, intent: WelfareIntent) {
        if let WelfareIntent::OpenAmbassador(page) = intent {
            self.outbox
                .push_back(xlqy_wire::encode_welfare_request(&WelfareAction::OpenAmbassador(page)));
            self.revision = self.revision.wrapping_add(1);
            return;
        }
        if self.game.welfare.pending && intent != WelfareIntent::Open {
            return;
        }
        let action = match intent {
            WelfareIntent::Open => WelfareAction::Status,
            WelfareIntent::ClaimChest(tier) => WelfareAction::ClaimChest(tier),
            WelfareIntent::SignIn => WelfareAction::SignIn,
            WelfareIntent::ClaimWeekly(tier) => WelfareAction::ClaimWeekly(tier),
            WelfareIntent::ClaimSeason(level) => WelfareAction::ClaimSeason(level),
            WelfareIntent::ClaimAchievement(id) => WelfareAction::ClaimAchievement(id),
            WelfareIntent::OpenAmbassador(_) => return,
        };
        self.game.welfare.pending = true;
        self.outbox
            .push_back(xlqy_wire::encode_welfare_request(&action));
        self.revision = self.revision.wrapping_add(1);
    }

    /// A 福利 status frame (`frame` is size-prefixed).
    pub(crate) fn receive_welfare_frame(&mut self, frame: &[u8]) {
        let Some(status) = xlqy_wire::decode_welfare_frame(frame) else {
            self.rejected_frames += 1;
            return;
        };
        if !status.message.is_empty() {
            self.game.notice(status.message.clone());
        }
        self.game.welfare.status = Some(status);
        self.game.welfare.pending = false;
        self.revision = self.revision.wrapping_add(1);
    }
}
