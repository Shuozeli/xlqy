use super::{LogCategory, LogEntry, LogPage, LogRequest, PlayerLog};

/// Entry rows the desktop 日志 window shows at once.
pub const LOG_VISIBLE_ROWS: usize = 10;

/// The desktop 日志 window: the shared paging state plus the first visible
/// row of the entry list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlayerLogWindow {
    log: PlayerLog,
    scroll: usize,
}

impl PlayerLogWindow {
    pub fn log(&self) -> &PlayerLog {
        &self.log
    }

    pub fn scroll(&self) -> usize {
        self.scroll
    }

    fn max_scroll(&self) -> usize {
        self.log.entries().len().saturating_sub(LOG_VISIBLE_ROWS)
    }

    /// The window opened: ask for the newest page once.
    pub fn open(&mut self) -> Option<LogRequest> {
        self.log.open()
    }

    pub fn select_filter(&mut self, filter: LogCategory) -> Option<LogRequest> {
        let request = self.log.set_filter(filter);
        if request.is_some() {
            self.scroll = 0;
        }
        request
    }

    /// Scroll to `line`; within one screen of the oldest loaded entry the
    /// next older page is requested.
    pub fn scroll_to(&mut self, line: usize) -> Option<LogRequest> {
        self.scroll = line.min(self.max_scroll());
        let shown = self.scroll + 2 * LOG_VISIBLE_ROWS;
        if shown < self.log.entries().len() {
            return None;
        }
        self.log.load_more()
    }

    pub fn apply_page(&mut self, page: LogPage) -> bool {
        self.log.apply_page(page)
    }

    /// New entries go on top; a list scrolled away from the top keeps
    /// showing the same rows.
    pub fn apply_append(&mut self, entries: Vec<LogEntry>) -> bool {
        let before = self.log.entries().len();
        let changed = self.log.apply_append(entries);
        if changed && self.scroll > 0 {
            let added = self.log.entries().len().saturating_sub(before);
            self.scroll = (self.scroll + added).min(self.max_scroll());
        }
        changed
    }
}
