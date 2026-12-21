//! Receipt ids a running assistant already counted.
//!
//! A delayed online-state clone can replay a receipt, so the runtime keeps the
//! ids it has seen and counts each grant once. The window is bounded: an
//! offline-trust (托管) character keeps its runtime for its whole trust time and
//! auto-picks-up for hours, so an unbounded set grew for the life of the
//! session. Replays arrive within seconds, far inside the newest
//! `CAPACITY` receipts.

use std::collections::{HashSet, VecDeque};

pub(crate) const CAPACITY: usize = 4096;

#[derive(Debug, Default, Clone)]
pub(crate) struct RecentReceipts {
    ids: HashSet<u64>,
    order: VecDeque<u64>,
}

impl RecentReceipts {
    /// Whether `id` is new; the oldest id leaves once the window is full.
    pub(crate) fn insert(&mut self, id: u64) -> bool {
        if !self.ids.insert(id) {
            return false;
        }
        self.order.push_back(id);
        if self.order.len() > CAPACITY {
            if let Some(oldest) = self.order.pop_front() {
                self.ids.remove(&oldest);
            }
        }
        true
    }

    pub(crate) fn clear(&mut self) {
        self.ids.clear();
        self.order.clear();
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.ids.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hours_of_pickups_keep_the_window_bounded() {
        // Arrange
        let mut receipts = RecentReceipts::default();

        // Act: ten hours of one grant every second.
        for id in 0..36_000 {
            receipts.insert(id);
        }

        // Assert
        assert_eq!(receipts.len(), CAPACITY);
        assert_eq!(receipts.order.len(), CAPACITY);
    }

    #[test]
    fn a_replayed_recent_receipt_is_not_counted_twice() {
        // Arrange
        let mut receipts = RecentReceipts::default();
        for id in 0..10_000 {
            receipts.insert(id);
        }

        // Act
        let replay = receipts.insert(9_999);

        // Assert
        assert!(!replay);
    }
}
