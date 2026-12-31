//! 停服更新 is said before it happens: at once, a minute before and ten
//! seconds before (`server admin restart-notice`). The stop itself comes from
//! outside; nothing here ends the server.

use xlqy3_shared::chat_channel;
use xlqy3_shared::models::S2cMsg;

use super::World;

/// It is said again when this much time is left.
const AGAIN_MS: [u64; 2] = [60_000, 10_000];
/// A stop that has not come this long after its time will not come.
const GIVEN_UP_MS: u64 = 5 * 60_000;

pub(crate) struct PlannedRestart {
    at_ms: u64,
    /// How often of [`AGAIN_MS`] it was said, or needs no saying.
    said: usize,
}

/// What everybody reads `left_ms` before the stop.
fn notice(at_ms: u64, left_ms: u64) -> [S2cMsg; 2] {
    let seconds = left_ms.div_ceil(1_000);
    let left = if seconds >= 60 {
        xlqy3_shared::tr!(
            "服务器将在 {} 分钟后更新，约 10 秒后自动重连，组队、挂机和摆摊会保留。\
             副本、交易和身上的临时状态会中断，副本的门票会退。",
            (seconds + 30) / 60
        )
    } else {
        xlqy3_shared::tr!(
            "服务器将在 {} 秒后更新，约 10 秒后自动重连，组队、挂机和摆摊会保留。",
            seconds
        )
    };
    let pin = xlqy3_shared::tr!("{} 服务器更新，会自动重连", clock_time(at_ms));
    [pinned(pin), chat_channel::announcement(left)]
}

fn clock_time(at_ms: u64) -> String {
    let (_, time) = crate::rewards::ambassador::local_now(at_ms);
    time.format("%H:%M").to_string()
}

/// The one line above the chat. It stays there until the next one, also when
/// the client has reconnected, so it says the time and not how long it is.
fn pinned(text: String) -> S2cMsg {
    S2cMsg::Chat {
        channel: chat_channel::GM,
        from: String::new(),
        to: String::new(),
        text,
    }
}

impl World {
    /// The server will be stopped in `left_ms`: tell everybody. Returns how
    /// many there are.
    pub(crate) fn announce_restart(&mut self, left_ms: u64) -> usize {
        let at_ms = self.simulation_clock.unix_time_ms().saturating_add(left_ms);
        let said = AGAIN_MS.iter().filter(|again| **again >= left_ms).count();
        self.planned_restart = Some(PlannedRestart { at_ms, said });
        self.tell_everybody(&notice(at_ms, left_ms));
        self.online.len()
    }

    /// The server is not stopped after all. Returns whether anybody was told
    /// it would be.
    pub(crate) fn call_off_restart(&mut self) -> bool {
        let Some(planned) = self.planned_restart.take() else {
            return false;
        };
        let text = xlqy3_shared::tr!("{} 的服务器更新取消了", clock_time(planned.at_ms));
        self.tell_everybody(&[pinned(text.clone()), chat_channel::announcement(text)]);
        true
    }

    /// Once a second.
    pub(super) fn count_down_to_the_restart(&mut self) {
        let now_ms = self.simulation_clock.unix_time_ms();
        let Some(planned) = &mut self.planned_restart else {
            return;
        };
        if now_ms > planned.at_ms.saturating_add(GIVEN_UP_MS) {
            tracing::warn!("the announced restart has not come");
            self.planned_restart = None;
            return;
        }
        let left_ms = planned.at_ms.saturating_sub(now_ms);
        let due = AGAIN_MS.iter().filter(|again| **again >= left_ms).count();
        if due <= planned.said || left_ms == 0 {
            return;
        }
        planned.said = due;
        let notice = notice(planned.at_ms, left_ms);
        self.tell_everybody(&notice);
    }

    /// For somebody who enters the game while the time runs.
    pub(crate) fn restart_notice(&self) -> Vec<S2cMsg> {
        let now_ms = self.simulation_clock.unix_time_ms();
        let at_ms = self.planned_restart.as_ref().map(|planned| planned.at_ms);
        match at_ms {
            Some(at_ms) if at_ms > now_ms => notice(at_ms, at_ms - now_ms).into(),
            _ => Vec::new(),
        }
    }

    fn tell_everybody(&self, messages: &[S2cMsg]) {
        for name in self.online.keys() {
            for message in messages {
                self.mailboxes.messages.post(name, message.clone());
            }
        }
    }
}

#[cfg(test)]
#[path = "planned_restart_tests.rs"]
mod tests;
