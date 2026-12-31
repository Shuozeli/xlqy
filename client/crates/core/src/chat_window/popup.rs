//! The chat popup: where it stands, what it lists and how far it is scrolled.
use super::{readable_text, ChatTab, ChatWindow, Moment};
use crate::{ChatLine, UiModel, WorldSnapshot};

/// The free part of the 800x600 screen: under the top bar, above the bottom one.
const FREE: (f32, f32, f32, f32) = (0.0, 18.0, 800.0, 535.0);

/// The popup in source pixels. `x` and `y` are on the screen, the size is the
/// one before 界面缩放.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PopupPlace {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Default for PopupPlace {
    fn default() -> Self {
        Self {
            x: 60.0,
            y: 60.0,
            width: 520.0,
            height: 360.0,
        }
    }
}

impl PopupPlace {
    pub const MIN_WIDTH: f32 = 360.0;
    pub const MIN_HEIGHT: f32 = 240.0;

    /// The same popup inside the free part of the screen, drawn `scale` times
    /// its size.
    pub fn fitted(self, scale: f32) -> Self {
        let (left, top, right, bottom) = FREE;
        let width = self.width.max(Self::MIN_WIDTH).min((right - left) / scale);
        let height = self.height.max(Self::MIN_HEIGHT).min((bottom - top) / scale);
        Self {
            x: self.x.min(right - width * scale).max(left),
            y: self.y.min(bottom - height * scale).max(top),
            width,
            height,
        }
    }

    pub fn moved(self, (dx, dy): (f32, f32), scale: f32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            ..self
        }
        .fitted(scale)
    }

    /// The lower right corner is dragged; the upper left one stands still.
    pub fn resized(self, (dx, dy): (f32, f32), scale: f32) -> Self {
        let (_, _, right, bottom) = FREE;
        Self {
            width: (self.width + dx / scale).clamp(Self::MIN_WIDTH, ((right - self.x) / scale).max(Self::MIN_WIDTH)),
            height: (self.height + dy / scale).clamp(Self::MIN_HEIGHT, ((bottom - self.y) / scale).max(Self::MIN_HEIGHT)),
            ..self
        }
        .fitted(scale)
    }

    pub(super) fn encode(self) -> String {
        [self.x, self.y, self.width, self.height]
            .map(|value| (value.round() as i32).to_string())
            .join(",")
    }

    pub(super) fn decode(stored: &str) -> Option<Self> {
        let numbers: Vec<i32> = stored.split(',').filter_map(|value| value.parse().ok()).collect();
        let [x, y, width, height] = <[i32; 4]>::try_from(numbers).ok()?.map(|value| value as f32);
        Some(Self { x, y, width, height })
    }
}

/// One entry of the list.
#[derive(Clone, Debug, PartialEq)]
pub enum ListedLine<'a> {
    Line {
        line: &'a ChatLine,
        at: Option<Moment>,
    },
    /// The lines after this one are of that day.
    Day(String),
}

/// What the open tab lists, the newest first: the running log and then the
/// earlier days, thinned out by the search.
pub fn log_entries<'a>(model: &'a UiModel, world: &'a WorldSnapshot) -> Vec<ListedLine<'a>> {
    let window = &model.chat_window;
    let me = world.char.name.as_str();
    let enabled = &model.chat_channel_enabled;
    let allowed = |line: &&ChatLine| crate::chat_route::options_allow(&model.system_options, line) && window.shows(line, me, enabled);
    let running = world
        .chat_log
        .iter()
        .rev()
        .filter(allowed)
        .map(|line| (line, window.moment_of(line.serial)));
    let past = window.past_lines(me, enabled).rev().map(|past| (&past.line, Some(past.at)));
    let query = window.search.trim().to_lowercase();
    let mut entries = Vec::new();
    let mut day = None;
    for (line, at) in running.chain(past) {
        if !query.is_empty() && !has_words(line, &query) {
            continue;
        }
        let of = at.map(|at| (at.month, at.day));
        if let (Some(newer), Some(older)) = (day, of) {
            if newer != older {
                entries.push(ListedLine::Day(window.day_label(newer)));
            }
        }
        day = of.or(day);
        entries.push(ListedLine::Line { line, at });
    }
    entries.extend(day.map(|day| ListedLine::Day(window.day_label(day))));
    entries
}

/// Whether the names or the readable text have the searched words, which are
/// in small letters. It is asked for every line of seven days in every frame,
/// so it copies a line only where that can matter.
fn has_words(line: &ChatLine, words: &str) -> bool {
    let has_case = words.chars().any(|letter| letter.is_alphabetic() && letter.to_uppercase().next() != Some(letter));
    let has = |text: &str| {
        if has_case {
            text.to_lowercase().contains(words)
        } else {
            text.contains(words)
        }
    };
    let may_name_a_place = line.text.contains(['[', ',']);
    has(&line.from) || has(&line.to) || if may_name_a_place { has(&readable_text(&line.text)) } else { has(&line.text) }
}

/// How far the list is scrolled up, counted from the newest entry.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LogScroll {
    /// Entries wholly under the lower edge.
    pub entries: usize,
    /// Rows of the next entry that are under it too.
    pub rows: usize,
}

impl LogScroll {
    pub fn is_at_end(self) -> bool {
        self == Self::default()
    }

    /// `added` new entries came in below; the lines being read stand still.
    pub fn keep_reading(&mut self, added: usize) {
        if !self.is_at_end() {
            self.entries += added;
        }
    }

    pub fn down(&mut self, rows: usize, mut height: impl FnMut(usize) -> usize) {
        let mut left = rows;
        while left > self.rows {
            if self.entries == 0 {
                *self = Self::default();
                return;
            }
            left -= self.rows;
            self.entries -= 1;
            self.rows = height(self.entries);
        }
        self.rows -= left;
    }

    pub fn up(&mut self, rows: usize, count: usize, mut height: impl FnMut(usize) -> usize) {
        self.rows += rows;
        while self.entries < count {
            let tall = height(self.entries).max(1);
            if self.rows < tall {
                break;
            }
            self.rows -= tall;
            self.entries += 1;
        }
    }

    /// Not further up than the oldest entry at the upper edge of `view` rows.
    pub fn limit(&mut self, view: usize, count: usize, mut height: impl FnMut(usize) -> usize) {
        let mut open = view;
        let mut last = count;
        while last > 0 {
            let tall = height(last - 1).max(1);
            last -= 1;
            if tall >= open {
                let furthest = Self {
                    entries: last,
                    rows: tall - open,
                };
                if (self.entries, self.rows) > (furthest.entries, furthest.rows) {
                    *self = furthest;
                }
                return;
            }
            open -= tall;
        }
        // Everything fits.
        *self = Self::default();
    }
}

impl ChatWindow {
    /// The name of a day in the player's calendar.
    pub(super) fn day_label(&self, (month, day): (u8, u8)) -> String {
        if self.is_today(month, day) {
            crate::tr!("今天").into()
        } else {
            format!("{month}-{day:02}")
        }
    }

    /// The kinds of system line the 系统 tab can be narrowed to.
    pub fn narrows_kinds(&self) -> bool {
        self.tab == ChatTab::System && !self.people_open
    }
}
