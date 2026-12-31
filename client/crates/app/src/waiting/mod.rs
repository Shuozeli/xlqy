//! The notice of a request that waits for the server's answer, for any
//! window of any client: what it says and in which stage it is. The window
//! draws it (a turning ring with the text beside it), this decides only when.
//!
//! An answer that comes at once shows nothing, so that nothing flickers. A
//! late one says that the network is slow and gives the window back. While
//! the client reconnects, the notice says that the request goes out again
//! only if it really does.

mod answers;
mod doing;

pub use answers::AnswerWatch;
pub use doing::doing;

/// An answer within this time shows no notice.
pub const UNSEEN_MS: u64 = 150;
/// After this time without an answer the network counts as slow.
pub const SLOW_MS: u64 = 5_000;

/// How far a request that waits is.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum WaitStage {
    /// Sent a moment ago; a window may lay a veil over what it changes.
    Answering,
    /// No answer for a long time; the window is free again.
    Slow,
    /// The connection is gone and is being restored.
    Reconnecting,
}

/// A request as its window knows it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WaitFor {
    /// What is being done, for example 「正在保存…」. Another text is
    /// another request.
    pub doing: &'static str,
    /// It is sent again by itself after a reconnect.
    pub sent_again: bool,
}

/// What the window shows now.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct WaitNote {
    pub stage: WaitStage,
    /// Fits a button: always what is being done.
    pub doing: &'static str,
    /// Fits a line: what is being done, or why it takes so long.
    pub text: &'static str,
}

impl WaitNote {
    /// The notice of a request that waits for `waited_ms`.
    fn after(waited_ms: u64, doing: &'static str) -> Self {
        if waited_ms < SLOW_MS {
            return Self { stage: WaitStage::Answering, doing, text: doing };
        }
        let text = xlqy_core::tr!("网络有点慢，还在等服务器…");
        Self { stage: WaitStage::Slow, doing, text }
    }
}

/// One request at a time, followed every frame.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Waiting {
    since: Option<(&'static str, u64)>,
}

impl Waiting {
    /// Nothing waits.
    pub const fn new() -> Self {
        Self { since: None }
    }

    /// The notice for `request` now; `None` while there is nothing to show.
    /// `now_ms` is any clock that only goes forward.
    pub fn follow(
        &mut self,
        request: Option<WaitFor>,
        reconnecting: bool,
        now_ms: u64,
    ) -> Option<WaitNote> {
        let Some(WaitFor { doing, sent_again }) = request else {
            self.since = None;
            return None;
        };
        if reconnecting {
            // The time of the lost connection does not count as waiting.
            self.since = None;
            return Some(WaitNote {
                stage: WaitStage::Reconnecting,
                doing,
                text: if sent_again {
                    xlqy_core::tr!("正在重新连接，连上后会再发一次")
                } else {
                    xlqy_core::tr!("正在重新连接…")
                },
            });
        }
        let since = match self.since {
            Some((same, since)) if same == doing => since,
            _ => now_ms,
        };
        self.since = Some((doing, since));
        let waited = now_ms.saturating_sub(since);
        (waited >= UNSEEN_MS).then(|| WaitNote::after(waited, doing))
    }
}

#[cfg(test)]
mod tests;
