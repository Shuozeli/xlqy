//! The chat window's own rules (`docs/design/chat-window.md`): which tab
//! shows a line, whom a private line belongs to and what is still unread.
//! Nothing here draws or talks to the server; both clients share it.

mod choices;
mod gain_feed;
mod history;
mod hud_layout;
pub mod hud_place;
mod line_text;
mod mention;
mod model;
mod popup;
mod private_talks;
pub mod side_panel;
mod system_box;
mod tab;
mod unread;

#[cfg(test)]
mod gain_feed_tests;
#[cfg(test)]
mod hud_place_tests;
#[cfg(test)]
mod mention_tests;
#[cfg(test)]
mod popup_tests;
#[cfg(test)]
mod system_box_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod unread_tests;

pub use choices::{encode_choices, restore_choices};
pub use gain_feed::{gain_feed, is_mergeable_gain};
pub use history::{ChatHistory, Moment, PastLine, HISTORY_DAYS};
pub use hud_place::HudChatPlace;
pub use line_text::{body_parts, line_parts, place_label, place_text, readable_text, LinePart};
pub use mention::{mention_choices, with_mention};
pub use model::{ChatWindow, TEXT_SIZES};
pub use popup::{log_entries, ListedLine, LogScroll, PopupPlace};
pub use private_talks::{private_partner, private_talks, PrivateTalk};
pub use system_box::{
    kind_color_rgb, kind_label, SystemBox, SystemFilterPreset, HIDEABLE_KINDS, LISTED_KINDS,
    MAX_ROWS, MIN_ROWS,
};
pub use tab::{tab_of, ChatTab};
pub use unread::unread_marks;

/// The ready phrases both clients offer.
pub fn phrases() -> [&'static str; 4] {
    [
        crate::tr!("组队刷怪啦！"),
        crate::tr!("求大侠带过任务"),
        crate::tr!("收强化宝石"),
        crate::tr!("杭州城集合"),
    ]
}
