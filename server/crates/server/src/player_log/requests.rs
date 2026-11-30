//! `C2sPlayerLogRequest` → `S2cPlayerLogPage` on the transport loop. The page
//! only reads the connection-owned player copy; a per-connection budget
//! answers floods with an empty throttled page instead of a full one.

use std::time::{Duration, Instant};

use xlqy3_shared::models::{C2sMsg, PlayerState};
use xlqy3_shared::player_log::codec;

const WINDOW: Duration = Duration::from_secs(10);
/// A phone scrolling through all 1,000 entries at 50 per page needs 20.
const REQUESTS_PER_WINDOW: u8 = 20;

#[derive(Debug)]
pub(crate) struct LogRequestLimiter {
    window_start: Instant,
    used: u8,
}

impl LogRequestLimiter {
    pub(crate) fn new() -> Self {
        Self::starting_at(Instant::now())
    }

    pub(super) fn starting_at(now: Instant) -> Self {
        Self {
            window_start: now,
            used: 0,
        }
    }

    fn allow_at(&mut self, now: Instant) -> bool {
        if now.duration_since(self.window_start) >= WINDOW {
            self.window_start = now;
            self.used = 0;
        }
        if self.used >= REQUESTS_PER_WINDOW {
            return false;
        }
        self.used += 1;
        true
    }

    /// The frame answering `msg`, or `None` when it is not a 日志 request.
    pub(crate) fn answer(&mut self, msg: &C2sMsg, player: &PlayerState) -> Option<Vec<u8>> {
        self.answer_at(msg, player, Instant::now())
    }

    pub(super) fn answer_at(
        &mut self,
        msg: &C2sMsg,
        player: &PlayerState,
        now: Instant,
    ) -> Option<Vec<u8>> {
        let C2sMsg::PlayerLogRequest {
            before_seq,
            limit,
            category,
        } = msg
        else {
            return None;
        };
        Some(if self.allow_at(now) {
            codec::page_frame(&player.event_log, *before_seq, *limit, *category)
        } else {
            codec::throttled_frame(*before_seq, *category)
        })
    }
}
