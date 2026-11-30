//! What the persistent asset store (IndexedDB in the browser) keeps.
//!
//! The store holds files under content-index cache keys. This ledger mirrors
//! its keys, sizes and last use so the adapter can decide, without reading
//! the store, which entries to delete: stale keys (their directory changed in
//! a newer content index) and the least recently used ones once the byte
//! budget is exceeded.

use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Record {
    bytes: u64,
    used: u64,
}

pub struct Ledger {
    budget: u64,
    total: u64,
    records: HashMap<String, Record>,
}

impl Ledger {
    pub fn new(budget: u64) -> Self {
        Self {
            budget,
            total: 0,
            records: HashMap::new(),
        }
    }

    pub fn total(&self) -> u64 {
        self.total
    }

    pub fn len(&self) -> usize {
        self.records.len()
    }

    pub fn contains(&self, key: &str) -> bool {
        self.records.contains_key(key)
    }

    /// Whether a file of `bytes` may be stored at all.
    pub fn admits(&self, bytes: u64) -> bool {
        bytes <= self.budget / 8
    }

    /// Record an entry found in the store at startup or written now.
    pub fn record(&mut self, key: String, bytes: u64, used: u64) {
        if let Some(old) = self.records.insert(key, Record { bytes, used }) {
            self.total -= old.bytes;
        }
        self.total += bytes;
    }

    pub fn touch(&mut self, key: &str, now: u64) {
        if let Some(record) = self.records.get_mut(key) {
            record.used = record.used.max(now);
        }
    }

    pub fn forget(&mut self, key: &str) {
        if let Some(old) = self.records.remove(key) {
            self.total -= old.bytes;
        }
    }

    /// Keys no longer current, plus the least recently used keys needed to
    /// bring the total within budget. The ledger forgets them; the caller
    /// deletes them from the store.
    pub fn evictions(&mut self, is_current: impl Fn(&str) -> bool) -> Vec<String> {
        let mut doomed: Vec<String> = self
            .records
            .keys()
            .filter(|key| !is_current(key))
            .cloned()
            .collect();
        for key in &doomed {
            self.forget(key);
        }
        if self.total > self.budget {
            let mut by_age: Vec<(u64, String)> = self
                .records
                .iter()
                .map(|(key, record)| (record.used, key.clone()))
                .collect();
            by_age.sort();
            for (_, key) in by_age {
                if self.total <= self.budget {
                    break;
                }
                self.forget(&key);
                doomed.push(key);
            }
        }
        doomed
    }
}
