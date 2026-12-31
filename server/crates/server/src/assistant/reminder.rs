//! A line for the player that is due after a while and then again and again,
//! for as long as there is a reason for it.

/// When the line is due, in milliseconds.
#[derive(Debug, Clone, Copy)]
pub(super) struct Pace {
    /// The reason has been there for so long.
    pub after: u64,
    /// The last line was so long ago.
    pub again: u64,
}

#[derive(Debug, Clone, Default)]
pub(super) struct Reminder {
    run_id: u64,
    since_ms: Option<u64>,
    told_at_ms: Option<u64>,
    due: bool,
}

impl Reminder {
    /// Once per decision. A new run of the assistant starts anew.
    pub(super) fn observe(&mut self, run_id: u64, now_ms: u64, reason: bool, pace: Pace) {
        if self.run_id != run_id {
            *self = Self {
                run_id,
                ..Self::default()
            };
        }
        if !reason {
            self.since_ms = None;
            return;
        }
        let since = *self.since_ms.get_or_insert(now_ms);
        let told_lately = self
            .told_at_ms
            .is_some_and(|told| now_ms.saturating_sub(told) < pace.again);
        if now_ms.saturating_sub(since) >= pace.after && !told_lately {
            self.told_at_ms = Some(now_ms);
            self.due = true;
        }
    }

    pub(super) fn take(&mut self) -> bool {
        std::mem::take(&mut self.due)
    }
}
