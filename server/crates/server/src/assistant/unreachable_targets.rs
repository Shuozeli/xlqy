//! Monsters and drops to which there is no way.
//!
//! The original hides a drop at the first refused walk, but only from a
//! character that stands, and gives up a monster after 50 refused walks. A
//! drop was otherwise asked for once a second until it disappeared, about 80
//! times, and the character stood there all the while. A few refused walks
//! from the same place are enough: the target is left alone for a while, and
//! may be tried again afterwards.
use super::{ActivityKind, Intent, Runtime};

/// Refused walks in a row, one a second.
pub(super) const TRIES: u8 = 5;
/// Refusals further apart than this are not in a row.
const IN_A_ROW_MS: u64 = 10_000;
pub(super) const LEFT_ALONE_MS: u64 = 60_000;
/// More than anyone sees at once; the oldest goes first.
const REMEMBERED: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct UnreachableTarget {
    entity_id: String,
    /// Where the character stood. From elsewhere there may be a way.
    from: (u16, u16),
    tries: u8,
    last_try_ms: u64,
    left_alone_until_ms: u64,
}

impl Runtime {
    /// The walk `intent` asked for was refused because there is no way. Call
    /// it before `navigation_rejected`, which ends the walk.
    pub(crate) fn remember_unreachable(&mut self, intent: &Intent, from: (u16, u16), now_ms: u64) {
        let Intent::NavigateToEntity {
            run_id,
            revision,
            navigation_id,
            activity: ActivityKind::Combat | ActivityKind::Pickup,
            target_entity_id,
            desired_range_x,
            ..
        } = intent
        else {
            return;
        };
        // Range zero: the monster is near enough already, and the character
        // only waits for his next attack.
        if *desired_range_x == 0
            || self.run_id != *run_id
            || self.revision != *revision
            || self.pending_navigation_id != Some(*navigation_id)
        {
            return;
        }
        let before = self
            .unreachable_targets
            .iter()
            .position(|known| known.entity_id == *target_entity_id)
            .map(|index| self.unreachable_targets.remove(index))
            .filter(|known| {
                known.from == from && now_ms.saturating_sub(known.last_try_ms) <= IN_A_ROW_MS
            });
        let tries = before.map_or(1, |known| known.tries.saturating_add(1));
        if self.unreachable_targets.len() >= REMEMBERED {
            self.unreachable_targets.remove(0);
        }
        self.unreachable_targets.push(UnreachableTarget {
            entity_id: target_entity_id.clone(),
            from,
            tries,
            last_try_ms: now_ms,
            left_alone_until_ms: if tries >= TRIES {
                now_ms + LEFT_ALONE_MS
            } else {
                0
            },
        });
    }

    /// Once per decision, before a target is chosen (`decision_at_ms`).
    pub(super) fn forget_unreachable_targets(&mut self, now_ms: u64) {
        self.unreachable_targets.retain(|known| {
            now_ms < known.left_alone_until_ms || now_ms <= known.last_try_ms + IN_A_ROW_MS
        });
    }

    /// The fight went forward, so the pet or a skill reaches the monster.
    pub(super) fn forget_unreachable_target(&mut self, entity_id: &str) {
        self.unreachable_targets
            .retain(|known| known.entity_id != entity_id);
    }

    pub(super) fn has_no_way_to(&self, entity_id: &str) -> bool {
        self.unreachable_targets.iter().any(|known| {
            known.entity_id == entity_id && self.decision_at_ms < known.left_alone_until_ms
        })
    }
}
