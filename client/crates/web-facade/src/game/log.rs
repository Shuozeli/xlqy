//! 日志 view: page requests and the server's pages / live entries, over the
//! shared `xlqy_core::player_log::PlayerLog` paging state.

use xlqy_core::player_log::{LogCategory, LogRequest};
use xlqy_wire::player_log::LogFrame;

use crate::WebClient;

/// 日志 intents from the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogAction {
    /// The 日志 view is shown: load the newest page once.
    Open,
    /// Scrolled to the end (or 加载更多).
    LoadMore,
    /// A category chip by wire value (0 = 全部).
    Filter(u8),
}

impl WebClient {
    pub(crate) fn log_action(&mut self, action: LogAction) {
        let log = &mut self.game.log;
        let request = match action {
            LogAction::Open => log.open(),
            LogAction::LoadMore => log.load_more(),
            LogAction::Filter(value) => log.set_filter(LogCategory::from_wire(value)),
        };
        self.send_log_request(request);
    }

    fn send_log_request(&mut self, request: Option<LogRequest>) {
        let Some(request) = request else {
            return;
        };
        self.outbox
            .push_back(xlqy_wire::encode_player_log_request(request));
        self.revision = self.revision.wrapping_add(1);
    }

    /// A 日志 page or live entries (`frame` is size-prefixed).
    pub(crate) fn receive_log_frame(&mut self, frame: &[u8]) {
        let changed = match xlqy_wire::decode_player_log_frame(frame) {
            Some(LogFrame::Page(page)) => self.game.log.apply_page(page),
            Some(LogFrame::Append(entries)) => self.game.log.apply_append(entries),
            None => {
                self.rejected_frames += 1;
                false
            }
        };
        if changed {
            self.revision = self.revision.wrapping_add(1);
        }
    }
}
