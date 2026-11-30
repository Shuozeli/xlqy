use super::{LogCategory, LogEntry, LogPage};

/// Entries a client keeps (the server's ring size).
pub const LOG_CAPACITY: usize = 1_000;
/// Entries asked for per page.
pub const LOG_PAGE_SIZE: u16 = 30;

/// A page to ask the server for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LogRequest {
    pub before_seq: u64,
    pub limit: u16,
    pub category: LogCategory,
}

/// Paging state of the 日志 view: the entries of the current filter, newest
/// first, and the cursor of the next older page.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlayerLog {
    filter: LogCategory,
    entries: Vec<LogEntry>,
    next_before_seq: u64,
    /// The first page of this filter arrived.
    loaded: bool,
    /// Cursor of the page in flight (0 = the first page).
    pending: Option<u64>,
}

impl PlayerLog {
    pub fn filter(&self) -> LogCategory {
        self.filter
    }

    /// Newest first.
    pub fn entries(&self) -> &[LogEntry] {
        &self.entries
    }

    pub fn loading(&self) -> bool {
        self.pending.is_some()
    }

    /// An older page exists (or the first page has not arrived yet).
    pub fn has_more(&self) -> bool {
        !self.loaded || self.next_before_seq != 0
    }

    fn request(&mut self, before_seq: u64) -> Option<LogRequest> {
        if self.pending.is_some() {
            return None;
        }
        self.pending = Some(before_seq);
        Some(LogRequest {
            before_seq,
            limit: LOG_PAGE_SIZE,
            category: self.filter,
        })
    }

    /// The 日志 view opened: ask for the newest page once.
    pub fn open(&mut self) -> Option<LogRequest> {
        if self.loaded {
            return None;
        }
        self.request(0)
    }

    /// Scrolled to the end: ask for the next older page.
    pub fn load_more(&mut self) -> Option<LogRequest> {
        if !self.loaded {
            return self.open();
        }
        if self.next_before_seq == 0 {
            return None;
        }
        self.request(self.next_before_seq)
    }

    /// A filter chip: start over with that category's newest page.
    pub fn set_filter(&mut self, filter: LogCategory) -> Option<LogRequest> {
        if filter == self.filter && (self.loaded || self.pending.is_some()) {
            return None;
        }
        *self = Self {
            filter,
            ..Self::default()
        };
        self.request(0)
    }

    /// Apply a page answer; stale answers (other filter or cursor) are
    /// ignored. Returns whether the view changed.
    pub fn apply_page(&mut self, page: LogPage) -> bool {
        if page.category != self.filter || self.pending != Some(page.request_before_seq) {
            return false;
        }
        self.pending = None;
        if page.throttled {
            return true;
        }
        let oldest = self.entries.last().map_or(u64::MAX, |entry| entry.seq);
        self.entries.extend(
            page.entries
                .into_iter()
                .filter(|entry| entry.seq < oldest && entry.in_filter(self.filter)),
        );
        self.next_before_seq = page.next_before_seq;
        self.loaded = true;
        self.trim();
        true
    }

    /// Live entries (oldest first). Before the first page arrives they are
    /// left to that page. Returns whether the view changed.
    pub fn apply_append(&mut self, entries: Vec<LogEntry>) -> bool {
        if !self.loaded {
            return false;
        }
        let mut changed = false;
        for entry in entries {
            let newest = self.entries.first().map_or(0, |entry| entry.seq);
            if entry.seq > newest && entry.in_filter(self.filter) {
                self.entries.insert(0, entry);
                changed = true;
            }
        }
        self.trim();
        changed
    }

    fn trim(&mut self) {
        if self.entries.len() > LOG_CAPACITY {
            self.entries.truncate(LOG_CAPACITY);
            self.next_before_seq = self.entries.last().map_or(0, |entry| entry.seq);
        }
    }
}
