//! Which clicks the server has not answered yet, for every window at once.
//!
//! The server works on the messages of a player one after the other. A ping
//! right behind a request therefore comes back when the request is done and
//! its answer is on the way here, whatever the answer is, also a silent one.
//! Servers of before do the same. No window needs a number of its own.

use std::collections::VecDeque;

use super::{WaitNote, UNSEEN_MS};

/// The server answers five pings in ten seconds and drops more; one of them
/// belongs to the display of the network delay.
const PINGS: usize = 4;
const PINGS_WITHIN_MS: u64 = 11_000;
/// Longer than this nothing is shown: the answer got lost.
const GIVEN_UP_MS: u64 = 20_000;
/// These pings are never the ones of the network delay, which count from 1.
const FIRST_NONCE: u32 = 1 << 31;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Asked {
    nonce: u32,
    at_ms: u64,
}

/// The requests on their way. `now_ms` is any clock that only goes forward.
#[derive(Debug, Default, Eq, PartialEq)]
pub struct AnswerWatch {
    waiting: VecDeque<Asked>,
    /// The latest pings, answered or not.
    pinged_at: VecDeque<u64>,
    pings: u32,
    doing: &'static str,
}

impl AnswerWatch {
    pub const fn new() -> Self {
        Self { waiting: VecDeque::new(), pinged_at: VecDeque::new(), pings: 0, doing: "" }
    }

    /// A request went out; `doing` is what its notice says. Returns the ping
    /// to send right behind it. Without one, it counts as answered with the
    /// request before it: no notice is better than a wrong one.
    pub fn sent(&mut self, doing: &'static str, now_ms: u64) -> Option<u32> {
        self.doing = doing;
        self.pinged_at.retain(|at| now_ms.saturating_sub(*at) < PINGS_WITHIN_MS);
        if self.pinged_at.len() >= PINGS {
            return None;
        }
        let nonce = FIRST_NONCE | self.pings;
        self.pings = self.pings.wrapping_add(1) & !FIRST_NONCE;
        self.pinged_at.push_back(now_ms);
        self.waiting.push_back(Asked { nonce, at_ms: now_ms });
        Some(nonce)
    }

    /// The server's answer to a ping: everything before it is done.
    pub fn answered(&mut self, nonce: u32) {
        if let Some(place) = self.waiting.iter().position(|asked| asked.nonce == nonce) {
            self.waiting.drain(..=place);
        }
    }

    /// The connection is gone, and with it every answer.
    pub fn forget(&mut self) {
        *self = Self { pings: self.pings, ..Self::new() };
    }

    /// The notice to show now.
    pub fn note(&self, now_ms: u64) -> Option<WaitNote> {
        let waited = now_ms.saturating_sub(self.waiting.front()?.at_ms);
        (UNSEEN_MS..GIVEN_UP_MS).contains(&waited).then(|| WaitNote::after(waited, self.doing))
    }
}

#[cfg(test)]
#[path = "answers_tests.rs"]
mod tests;
