//! Monsters that go out of sight on the way to them.
//!
//! A monster behind an obstacle is near, but the way to it leads away from
//! it, until it is out of sight and the assistant lets go of it. Roaming then
//! takes the character back to where he sees it again. Without a memory he
//! ran to and fro between the two places for the rest of the hour (found by
//! the play simulator, 2026-12-24).
use super::Runtime;

/// Losing the same monster again within this time means running in circles.
const SOON_MS: u64 = 30_000;
const LEFT_ALONE_MS: u64 = 60_000;
/// More than anyone sees at once; the oldest goes first.
const REMEMBERED: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct LostTarget {
    entity_id: String,
    lost_at_ms: u64,
    left_alone_until_ms: u64,
}

impl Runtime {
    pub(super) fn remember_lost_target(&mut self, entity_id: &str, now_ms: u64) {
        let before = self
            .lost_targets
            .iter()
            .position(|lost| lost.entity_id == entity_id)
            .map(|index| self.lost_targets.remove(index));
        let again = before.is_some_and(|lost| now_ms.saturating_sub(lost.lost_at_ms) <= SOON_MS);
        if self.lost_targets.len() >= REMEMBERED {
            self.lost_targets.remove(0);
        }
        self.lost_targets.push(LostTarget {
            entity_id: entity_id.to_string(),
            lost_at_ms: now_ms,
            left_alone_until_ms: if again { now_ms + LEFT_ALONE_MS } else { 0 },
        });
    }

    /// Once per decision, before a target is chosen.
    pub(super) fn forget_lost_targets(&mut self, now_ms: u64) {
        self.lost_targets.retain(|lost| {
            now_ms < lost.left_alone_until_ms || now_ms <= lost.lost_at_ms + SOON_MS
        });
        self.decision_at_ms = now_ms;
    }

    pub(super) fn leaves_alone(&self, entity_id: &str) -> bool {
        self.lost_targets.iter().any(|lost| {
            lost.entity_id == entity_id && self.decision_at_ms < lost.left_alone_until_ms
        })
    }
}
