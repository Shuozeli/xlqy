//! Byte budget for whole skill-effect sets, least recently used first.
//!
//! A set is admitted only as a whole. Pinned sets (skills on the quick bar)
//! are never evicted to make room; a set that cannot fit without evicting a
//! pinned one is refused and the caller keeps the lazy per-frame path.

use std::collections::HashSet;

/// Decoded bytes retained for skill-effect sets.
pub(crate) const EFFECT_SET_BUDGET: usize = 256 * 1024 * 1024;
/// Bar skills larger than this load on cast instead of at map entry.
pub(crate) const BAR_PRELOAD_MAX_SET: usize = 64 * 1024 * 1024;

#[derive(Debug, Default)]
pub(crate) struct EffectLru {
    budget: usize,
    bytes: usize,
    /// Oldest first.
    entries: Vec<(String, usize)>,
}

impl EffectLru {
    pub(crate) fn new(budget: usize) -> Self {
        Self {
            budget,
            ..Self::default()
        }
    }

    #[cfg(test)]
    pub(crate) fn bytes(&self) -> usize {
        self.bytes
    }

    pub(crate) fn contains(&self, id: &str) -> bool {
        self.entries.iter().any(|(entry, _)| entry == id)
    }

    pub(crate) fn touch(&mut self, id: &str) {
        if let Some(index) = self.entries.iter().position(|(entry, _)| entry == id) {
            let entry = self.entries.remove(index);
            self.entries.push(entry);
        }
    }

    /// Admit `id` (or refresh it). `Some(evicted)` lists the sets dropped to
    /// make room; `None` means the set was refused and nothing changed.
    pub(crate) fn admit(
        &mut self,
        id: &str,
        bytes: usize,
        pinned: &HashSet<String>,
    ) -> Option<Vec<String>> {
        if self.contains(id) {
            self.touch(id);
            return Some(Vec::new());
        }
        if bytes > self.budget {
            return None;
        }
        let evictable = self
            .entries
            .iter()
            .filter(|(entry, _)| !pinned.contains(entry))
            .map(|(_, size)| size)
            .sum::<usize>();
        if self.bytes - evictable + bytes > self.budget {
            return None;
        }
        let mut evicted = Vec::new();
        while self.bytes + bytes > self.budget {
            let index = self
                .entries
                .iter()
                .position(|(entry, _)| !pinned.contains(entry))?;
            let (entry, size) = self.entries.remove(index);
            self.bytes -= size;
            evicted.push(entry);
        }
        self.bytes += bytes;
        self.entries.push((id.to_owned(), bytes));
        Some(evicted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pinned(ids: &[&str]) -> HashSet<String> {
        ids.iter().map(|id| (*id).to_owned()).collect()
    }

    #[test]
    fn oldest_unpinned_set_is_evicted_to_fit_a_new_one() {
        // Arrange
        let mut lru = EffectLru::new(100);
        lru.admit("bar", 40, &pinned(&["bar"]));
        lru.admit("old", 30, &pinned(&["bar"]));
        lru.admit("recent", 20, &pinned(&["bar"]));
        lru.touch("old");

        // Act
        let evicted = lru.admit("cast", 30, &pinned(&["bar"]));

        // Assert
        assert_eq!(evicted, Some(vec!["recent".to_owned()]));
        assert!(lru.contains("bar") && lru.contains("old") && lru.contains("cast"));
        assert_eq!(lru.bytes(), 100);
    }

    #[test]
    fn set_that_would_evict_a_pinned_set_is_refused() {
        // Arrange
        let mut lru = EffectLru::new(100);
        lru.admit("bar", 80, &pinned(&["bar"]));

        // Act
        let admitted = lru.admit("huge", 30, &pinned(&["bar"]));

        // Assert
        assert_eq!(admitted, None);
        assert!(!lru.contains("huge"));
        assert_eq!(lru.bytes(), 80);
    }

    #[test]
    fn set_larger_than_the_budget_is_refused() {
        // Arrange
        let mut lru = EffectLru::new(EFFECT_SET_BUDGET);

        // Act
        let admitted = lru.admit("everything", EFFECT_SET_BUDGET + 1, &pinned(&[]));

        // Assert
        assert_eq!(admitted, None);
    }

    #[test]
    fn readmitting_a_resident_set_only_refreshes_it() {
        // Arrange
        let mut lru = EffectLru::new(100);
        lru.admit("a", 60, &pinned(&[]));

        // Act
        let again = lru.admit("a", 60, &pinned(&[]));

        // Assert
        assert_eq!(again, Some(Vec::new()));
        assert_eq!(lru.bytes(), 60);
    }
}
