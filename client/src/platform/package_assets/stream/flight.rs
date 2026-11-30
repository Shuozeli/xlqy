//! One fetch per file at a time, and a bound on concurrent fetches.
//!
//! Before this, every frame of an actor that was still loading asked for the
//! same sheet, so one sheet could be downloaded dozens of times while the
//! first copy was in flight. A request now *leads* a file's fetch or
//! *follows* the leader and reads the result from the memory cache.

use std::collections::HashSet;

#[derive(Debug, Eq, PartialEq)]
pub enum Role {
    Lead,
    Follow,
}

#[derive(Default)]
pub struct Flights {
    running: HashSet<String>,
}

impl Flights {
    pub fn join(&mut self, key: &str) -> Role {
        if self.running.insert(key.to_owned()) {
            Role::Lead
        } else {
            Role::Follow
        }
    }

    pub fn is_running(&self, key: &str) -> bool {
        self.running.contains(key)
    }

    /// The leader finished (with or without bytes); followers stop waiting.
    pub fn land(&mut self, key: &str) {
        self.running.remove(key);
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.running.len()
    }
}

/// Counting gate on network requests. Browsers queue beyond six
/// connections per origin anyway; a bound keeps a map entry from queueing
/// hundreds of requests ahead of the ones the next frame needs.
pub struct Gate {
    limit: usize,
    active: usize,
    peak: usize,
}

impl Gate {
    pub fn new(limit: usize) -> Self {
        Self {
            limit: limit.max(1),
            active: 0,
            peak: 0,
        }
    }

    pub fn try_enter(&mut self) -> bool {
        if self.active >= self.limit {
            return false;
        }
        self.active += 1;
        self.peak = self.peak.max(self.active);
        true
    }

    pub fn leave(&mut self) {
        self.active = self.active.saturating_sub(1);
    }

    pub fn active(&self) -> usize {
        self.active
    }

    pub fn peak(&self) -> usize {
        self.peak
    }
}
