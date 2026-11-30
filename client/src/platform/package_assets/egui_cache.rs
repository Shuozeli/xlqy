use std::collections::HashMap;
use std::sync::Arc;

const MAX_PENDING: usize = 16;
const MAX_ENTRIES: usize = 256;
const MAX_READY_BYTES: usize = 64 * 1024 * 1024;

pub enum Lookup {
    Pending,
    Ready(Arc<[u8]>, Option<String>),
    Failed(String),
}

enum Entry {
    Pending(u64),
    Ready {
        bytes: Arc<[u8]>,
        mime: Option<String>,
        used: u64,
    },
    Failed {
        message: String,
        used: u64,
    },
}

pub struct CacheState {
    entries: HashMap<String, Entry>,
    ticket: u64,
    tick: u64,
    ready_bytes: usize,
    pending: usize,
    ready_byte_limit: usize,
}

impl Default for CacheState {
    fn default() -> Self {
        Self {
            entries: HashMap::new(),
            ticket: 0,
            tick: 0,
            ready_bytes: 0,
            pending: 0,
            ready_byte_limit: MAX_READY_BYTES,
        }
    }
}

impl CacheState {
    #[cfg(test)]
    pub fn with_ready_byte_limit(limit: usize) -> Self {
        Self {
            ready_byte_limit: limit,
            ..Self::default()
        }
    }

    fn next_tick(&mut self) -> u64 {
        self.tick = self.tick.wrapping_add(1);
        self.tick
    }

    pub fn lookup(&mut self, uri: &str) -> Option<Lookup> {
        let tick = self.next_tick();
        let entry = self.entries.get_mut(uri)?;
        Some(match entry {
            Entry::Pending(_) => Lookup::Pending,
            Entry::Ready { bytes, mime, used } => {
                *used = tick;
                Lookup::Ready(Arc::clone(bytes), mime.clone())
            }
            Entry::Failed { message, used } => {
                *used = tick;
                Lookup::Failed(message.clone())
            }
        })
    }

    pub fn begin(&mut self, uri: &str) -> Option<u64> {
        if self.pending >= MAX_PENDING || self.entries.contains_key(uri) {
            return None;
        }
        self.ticket = self.ticket.wrapping_add(1);
        let ticket = self.ticket;
        self.entries.insert(uri.to_owned(), Entry::Pending(ticket));
        self.pending += 1;
        Some(ticket)
    }

    pub fn finish(
        &mut self,
        uri: &str,
        ticket: u64,
        result: Result<(Arc<[u8]>, Option<String>), String>,
    ) -> bool {
        if !matches!(self.entries.get(uri), Some(Entry::Pending(current)) if *current == ticket) {
            return false;
        }
        self.entries.remove(uri);
        self.pending -= 1;
        let used = self.next_tick();
        match result {
            Ok((bytes, mime)) => {
                self.ready_bytes = self.ready_bytes.saturating_add(bytes.len());
                self.entries
                    .insert(uri.to_owned(), Entry::Ready { bytes, mime, used });
            }
            Err(message) => {
                self.entries
                    .insert(uri.to_owned(), Entry::Failed { message, used });
            }
        }
        self.evict();
        true
    }

    pub fn forget(&mut self, uri: &str) {
        match self.entries.remove(uri) {
            Some(Entry::Pending(_)) => self.pending -= 1,
            Some(Entry::Ready { bytes, .. }) => self.ready_bytes -= bytes.len(),
            _ => {}
        }
    }

    pub fn forget_all(&mut self) {
        self.entries.clear();
        self.ready_bytes = 0;
        self.pending = 0;
    }

    pub fn byte_size(&self) -> usize {
        self.ready_bytes
            + self
                .entries
                .iter()
                .map(|(uri, entry)| {
                    uri.len()
                        + match entry {
                            Entry::Failed { message, .. } => message.len(),
                            Entry::Ready { mime, .. } => mime.as_ref().map_or(0, String::len),
                            Entry::Pending(_) => 0,
                        }
                })
                .sum::<usize>()
    }

    pub fn has_pending(&self) -> bool {
        self.pending > 0
    }

    fn evict(&mut self) {
        while self.entries.len() > MAX_ENTRIES || self.ready_bytes > self.ready_byte_limit {
            let oldest = self
                .entries
                .iter()
                .filter_map(|(uri, entry)| match entry {
                    Entry::Pending(_) => None,
                    Entry::Ready { used, .. } | Entry::Failed { used, .. } => Some((uri, *used)),
                })
                .min_by_key(|(_, used)| *used)
                .map(|(uri, _)| uri.clone());
            let Some(uri) = oldest else {
                break;
            };
            self.forget(&uri);
        }
    }
}

#[cfg(test)]
#[path = "egui_cache_tests.rs"]
mod tests;
