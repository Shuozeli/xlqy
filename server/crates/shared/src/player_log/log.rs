use std::collections::VecDeque;
use std::sync::Arc;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::{PlayerLogCategory, PlayerLogEntry, PlayerLogKind};

/// Durable layout version of [`PlayerEventLog`]; any other value fails closed.
pub const SCHEMA_VERSION: u32 = 1;
/// Entries kept per character (oldest dropped first).
pub const CAPACITY: usize = 1_000;
/// Page size when a request asks for 0, and the largest page served.
pub const PAGE_DEFAULT: usize = 30;
pub const PAGE_MAX: usize = 50;

#[derive(Debug, Clone, Default)]
struct Inner {
    entries: VecDeque<PlayerLogEntry>,
    /// Last assigned sequence (0 = none yet). Never reused, also after the
    /// ring drops old entries.
    last_seq: u64,
    /// Highest process-local item receipt id already logged. Runtime only:
    /// receipt ids restart with the process and receipts are never stored.
    receipt_watermark: u64,
}

/// Ring buffer of the newest [`CAPACITY`] events of one character.
/// Copy-on-write: cloning a `PlayerState` shares the entries.
#[derive(Debug, Clone, Default)]
pub struct PlayerEventLog(Arc<Inner>);

/// One page, newest first; `next_before_seq` 0 = no older matching entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerLogPage<'a> {
    pub entries: Vec<&'a PlayerLogEntry>,
    pub next_before_seq: u64,
}

impl PartialEq for PlayerEventLog {
    fn eq(&self, other: &Self) -> bool {
        self.0.last_seq == other.0.last_seq && self.0.entries == other.0.entries
    }
}

impl Eq for PlayerEventLog {}

impl PlayerEventLog {
    /// Append `entry` stamped with the next sequence and `at_unix_ms`.
    pub fn push(&mut self, mut entry: PlayerLogEntry, at_unix_ms: u64) -> u64 {
        let inner = Arc::make_mut(&mut self.0);
        inner.last_seq = inner.last_seq.saturating_add(1);
        entry.seq = inner.last_seq;
        entry.at = at_unix_ms;
        inner.entries.push_back(entry);
        while inner.entries.len() > CAPACITY {
            inner.entries.pop_front();
        }
        inner.last_seq
    }

    pub fn last_seq(&self) -> u64 {
        self.0.last_seq
    }

    pub fn len(&self) -> usize {
        self.0.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.entries.is_empty()
    }

    /// Drain staged entries newer than `after_seq`, leaving `last_seq` and
    /// `receipt_watermark` intact while emptying the in-memory buffer.
    pub fn drain_entries_after(&mut self, after_seq: u64) -> Vec<PlayerLogEntry> {
        if self.0.entries.is_empty() {
            return Vec::new();
        }
        let inner = Arc::make_mut(&mut self.0);
        inner
            .entries
            .drain(..)
            .filter(|entry| entry.seq > after_seq)
            .collect()
    }

    /// Drop staged entries without touching `last_seq` or `receipt_watermark`.
    pub fn clear_entries(&mut self) {
        if self.0.entries.is_empty() {
            return;
        }
        Arc::make_mut(&mut self.0).entries.clear();
    }

    /// Oldest first.
    pub fn entries(&self) -> impl DoubleEndedIterator<Item = &PlayerLogEntry> {
        self.0.entries.iter()
    }

    /// Entries with a sequence above `seq`, oldest first.
    pub fn since(&self, seq: u64) -> impl DoubleEndedIterator<Item = &PlayerLogEntry> {
        let start = self.0.entries.partition_point(|entry| entry.seq <= seq);
        self.0.entries.range(start..)
    }

    /// Net gold the entries after `seq` already explain.
    pub fn gold_since(&self, seq: u64) -> i64 {
        self.since(seq)
            .fold(0_i64, |sum, entry| sum.saturating_add(entry.gold_delta))
    }

    /// Newest-first page of entries older than `before_seq` (0 = newest).
    pub fn page(
        &self,
        before_seq: u64,
        limit: usize,
        category: PlayerLogCategory,
    ) -> PlayerLogPage<'_> {
        let limit = match limit {
            0 => PAGE_DEFAULT,
            limit => limit.min(PAGE_MAX),
        };
        let end = if before_seq == 0 {
            self.0.entries.len()
        } else {
            self.0
                .entries
                .partition_point(|entry| entry.seq < before_seq)
        };
        let mut matching = self
            .0
            .entries
            .range(..end)
            .rev()
            .filter(|entry| category == PlayerLogCategory::All || entry.cat == category);
        let entries: Vec<_> = matching.by_ref().take(limit).collect();
        let next_before_seq = match (entries.last(), matching.next()) {
            (Some(last), Some(_)) => last.seq,
            _ => 0,
        };
        PlayerLogPage {
            entries,
            next_before_seq,
        }
    }

    pub fn receipt_watermark(&self) -> u64 {
        self.0.receipt_watermark
    }

    /// Mark item receipts up to `id` as logged (never moves backwards).
    pub fn advance_receipt_watermark(&mut self, id: u64) {
        if id > self.0.receipt_watermark {
            Arc::make_mut(&mut self.0).receipt_watermark = id;
        }
    }

    fn validate(stored: &StoredLog) -> Result<(), String> {
        if stored.schema_version != SCHEMA_VERSION {
            return Err(format!(
                "unsupported player event log version {} (server supports {SCHEMA_VERSION})",
                stored.schema_version
            ));
        }
        if stored.entries.len() > CAPACITY {
            return Err("player event log holds more than 1000 entries".into());
        }
        let mut previous = 0;
        for entry in &stored.entries {
            if entry.seq <= previous || entry.seq > stored.last_seq {
                return Err("player event log sequences are not increasing".into());
            }
            if entry.cat == PlayerLogCategory::All || entry.kind == PlayerLogKind::Unknown {
                return Err("player event log entry has no category or kind".into());
            }
            previous = entry.seq;
        }
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredLog {
    schema_version: u32,
    last_seq: u64,
    entries: VecDeque<PlayerLogEntry>,
}

#[derive(Serialize)]
struct StoredLogRef<'a> {
    schema_version: u32,
    last_seq: u64,
    entries: &'a VecDeque<PlayerLogEntry>,
}

impl Serialize for PlayerEventLog {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        StoredLogRef {
            schema_version: SCHEMA_VERSION,
            last_seq: self.0.last_seq,
            entries: &self.0.entries,
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for PlayerEventLog {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let stored = StoredLog::deserialize(deserializer)?;
        Self::validate(&stored).map_err(serde::de::Error::custom)?;
        Ok(Self(Arc::new(Inner {
            entries: stored.entries,
            last_seq: stored.last_seq,
            receipt_watermark: 0,
        })))
    }
}
