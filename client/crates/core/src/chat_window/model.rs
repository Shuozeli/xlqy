use std::collections::BTreeMap;

use super::{
    private_partner, tab_of, ChatHistory, ChatTab, HudChatPlace, Moment, PastLine, PopupPlace,
    SystemBox,
};
use crate::chat_route::LOG_LINE_CAP;
use crate::event::ChatChannel;
use crate::world::SystemLineKind;
use crate::ChatLine;

/// The text sizes to choose from, in source pixels.
pub const TEXT_SIZES: [u8; 3] = [12, 14, 16];

/// What the player chose for the chat window and has read in it.
#[derive(Clone, Debug, PartialEq)]
pub struct ChatWindow {
    pub tab: ChatTab,
    /// The person whose private lines are open; `None` shows all of them.
    pub partner: Option<String>,
    /// Whether the overview shows loot too. The other kinds follow
    /// `UiModel::chat_channel_enabled`, which has the same order.
    pub loot_in_overview: bool,
    /// Not on the screen: nothing counts as read.
    pub folded: bool,
    pub phrases_open: bool,
    /// The list of the people around stands in place of the open tab.
    pub people_open: bool,
    /// What the open tab is searched for.
    pub search: String,
    /// The one kind of line the 系统 tab shows; `None` shows them all.
    pub only_kind: Option<SystemLineKind>,
    pub popup: PopupPlace,
    pub hud_place: HudChatPlace,
    pub(crate) hud: super::hud_layout::HudLayouts,
    pub system_box: SystemBox,
    /// The send channel from before a channel tab was opened.
    pub(crate) chosen_channel: Option<ChatChannel>,
    /// What the line being written shows: its place and its "[name]".
    pub(crate) shown: Option<(String, String)>,
    /// How often something was put into the line other than by typing.
    pub(crate) inserted: u32,
    text_size: usize,
    /// The last line number read of each person's private lines.
    seen: BTreeMap<String, u64>,
    /// The numbers of the lines that name me and were not looked at.
    pub(super) mentions: Vec<u64>,
    /// When each line came in.
    times: BTreeMap<u64, Moment>,
    /// The character the running log belongs to.
    owner: String,
    now: Moment,
    pub history: ChatHistory,
}

impl Default for ChatWindow {
    fn default() -> Self {
        Self {
            tab: ChatTab::default(),
            partner: None,
            // Loot would push the talk out of sight; it has its own tab.
            loot_in_overview: false,
            folded: false,
            phrases_open: false,
            people_open: false,
            search: String::new(),
            only_kind: None,
            popup: PopupPlace::default(),
            hud_place: HudChatPlace::default(),
            hud: Default::default(),
            system_box: SystemBox::default(),
            chosen_channel: None,
            shown: None,
            inserted: 0,
            text_size: 0,
            seen: BTreeMap::new(),
            mentions: Vec::new(),
            times: BTreeMap::new(),
            owner: String::new(),
            now: Moment::default(),
            history: ChatHistory::default(),
        }
    }
}

impl ChatWindow {
    /// Counts up when something is put into the line being written. The phone
    /// has its own text box and then takes the line over.
    pub fn inserted(&self) -> u32 {
        self.inserted
    }

    pub fn text_size(&self) -> u8 {
        TEXT_SIZES[self.text_size]
    }

    pub fn next_text_size(&mut self) {
        self.text_size = (self.text_size + 1) % TEXT_SIZES.len();
    }

    pub(super) fn set_text_size(&mut self, stored: &str) {
        if let Some(index) = TEXT_SIZES.iter().position(|size| size.to_string() == stored) {
            self.text_size = index;
        }
    }

    /// Whether the open tab shows `line`. `enabled` are the channel switches,
    /// which only thin out the overview.
    pub fn shows(&self, line: &ChatLine, me: &str, enabled: &[bool; 7]) -> bool {
        let Some(kind) = tab_of(line) else {
            return false;
        };
        match self.tab {
            ChatTab::Overview => kind
                .kind_index()
                .is_some_and(|index| *enabled.get(index).unwrap_or(&self.loot_in_overview)),
            ChatTab::Private => {
                kind == ChatTab::Private
                    && self
                        .partner
                        .as_deref()
                        .is_none_or(|open| private_partner(line, me) == Some(open))
            }
            ChatTab::System => kind == ChatTab::System && self.only_kind.is_none_or(|only| line.kind() == only),
            tab => kind == tab,
        }
    }

    pub(super) fn has_seen(&self, name: &str, serial: u64) -> bool {
        self.seen.get(name).is_some_and(|last| serial <= *last)
    }

    /// Called once a frame with the log and the player's clock: new lines get
    /// their time and go into the history, and private lines on screen count
    /// as read.
    pub fn observe(&mut self, log: &[ChatLine], me: &str, now: Moment) {
        self.now = now;
        let last_timed = self.last_timed();
        let restarted = log.last().is_some_and(|line| line.serial < last_timed);
        if restarted || self.owner != me {
            // Line numbers start again with a new log.
            self.times.clear();
            self.seen.clear();
            self.mentions.clear();
            self.system_box.log_restarted();
            self.history.close_log();
            self.owner = me.to_owned();
        }
        let last_timed = self.last_timed();
        let new = log.iter().rev().take_while(|line| line.serial > last_timed).count();
        for line in &log[log.len() - new..] {
            self.times.insert(line.serial, now);
            self.history.record(me, line, now);
            self.note_new(line, me);
        }
        while self.times.len() > 2 * LOG_LINE_CAP {
            self.times.pop_first();
        }
        if !self.folded {
            self.mark_shown_read(log, me);
        }
    }

    pub fn clear_system_box(&mut self) {
        let last = self.last_timed();
        self.system_box.clear(last);
    }

    fn last_timed(&self) -> u64 {
        self.times.last_key_value().map_or(0, |(serial, _)| *serial)
    }

    /// The lines of earlier days that the open tab shows, oldest first.
    pub fn past_lines<'a>(
        &'a self,
        me: &'a str,
        enabled: &'a [bool; 7],
    ) -> impl DoubleEndedIterator<Item = &'a PastLine> {
        self.history.past(me).filter(move |past| self.shows(&past.line, me, enabled))
    }

    /// The time in front of a past line, with the date unless it is today's.
    pub fn past_label(&self, at: Moment) -> String {
        let time = format!("{:02}:{:02}", at.minute_of_day / 60, at.minute_of_day % 60);
        if self.is_today(at.month, at.day) {
            time
        } else {
            format!("{}-{:02} {time}", at.month, at.day)
        }
    }

    pub(super) fn is_today(&self, month: u8, day: u8) -> bool {
        (month, day) == (self.now.month, self.now.day)
    }

    /// When a line came in, as minutes of the day.
    pub fn time_of(&self, serial: u64) -> Option<u16> {
        self.moment_of(serial).map(|at| at.minute_of_day)
    }

    pub fn moment_of(&self, serial: u64) -> Option<Moment> {
        self.times.get(&serial).copied()
    }

    pub(super) fn see(&mut self, name: &str, serial: u64) {
        self.seen.insert(name.to_owned(), serial);
    }

    pub(super) fn mark_read(&mut self, log: &[ChatLine], me: &str) {
        for line in log {
            let Some(name) = private_partner(line, me) else {
                continue;
            };
            let open = self.partner.as_deref().is_none_or(|partner| partner == name);
            if open && !self.has_seen(name, line.serial) {
                self.seen.insert(name.to_owned(), line.serial);
            }
        }
    }

    pub fn log_cleared(&mut self) {
        self.seen.clear();
        self.mentions.clear();
        self.times.clear();
        self.system_box.log_restarted();
        self.history.clear();
    }
}
