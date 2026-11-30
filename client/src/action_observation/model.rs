use std::collections::VecDeque;
use xlqy_wire::ActionOutcome;

pub(super) const CAPACITY: usize = 128;

pub(super) type History = BoundedHistory<ActionOutcome>;

pub(super) struct BoundedHistory<T> {
    pub epoch: u32,
    pub latest: u32,
    pub exhausted: bool,
    pub events: VecDeque<(u32, T)>,
}

impl<T> Default for BoundedHistory<T> {
    fn default() -> Self {
        Self {
            epoch: 0,
            latest: 0,
            exhausted: false,
            events: VecDeque::new(),
        }
    }
}

impl<T: Clone> BoundedHistory<T> {
    pub fn new_connection(&mut self) {
        self.epoch = self.epoch.checked_add(1).unwrap_or_else(|| {
            self.exhausted = true;
            self.epoch
        });
        // Sequence is monotonic across reconnects; epoch also invalidates runs.
        self.events.clear();
    }

    pub fn record(&mut self, action: &T) {
        let Some(next) = self.latest.checked_add(1) else {
            self.exhausted = true;
            return;
        };
        self.latest = next;
        if self.events.len() == CAPACITY {
            self.events.pop_front();
        }
        self.events.push_back((next, action.clone()));
    }

    pub fn gap_after(&self, after: u32) -> bool {
        self.exhausted
            || after > self.latest
            || self
                .events
                .front()
                .map_or(after < self.latest, |(first, _)| {
                    after.saturating_add(1) < *first
                })
    }
}
