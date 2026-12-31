//! What the player has not looked at yet: private lines and lines naming him.
use super::{private_partner, ChatTab, ChatWindow, LinePart};
use crate::{ChatLine, UiModel, WorldSnapshot};

impl ChatWindow {
    /// A line came in that was not there before.
    pub(super) fn note_new(&mut self, line: &ChatLine, me: &str) {
        match private_partner(line, me) {
            // An answer shows that what the other one said was read.
            Some(partner) if line.from == me => {
                let partner = partner.to_owned();
                self.see(&partner, line.serial);
            }
            Some(_) => {}
            None if names_me(line, me) => self.mentions.push(line.serial),
            None => {}
        }
    }

    /// The open tab is on the screen: what it shows counts as read.
    pub(super) fn mark_shown_read(&mut self, log: &[ChatLine], me: &str) {
        if self.people_open {
            return;
        }
        if self.tab == ChatTab::Private {
            self.mark_read(log, me);
        }
        if !self.mentions.is_empty() {
            let mut unread = std::mem::take(&mut self.mentions);
            unread.retain(|serial| {
                let line = log.iter().rev().find(|line| line.serial == *serial);
                line.is_some_and(|line| !self.shows(line, me, &[true; 7]))
            });
            self.mentions = unread;
        }
    }
}

fn names_me(line: &ChatLine, me: &str) -> bool {
    !line.from.is_empty() && line.from != me && super::body_parts(line, me).iter().any(|part| matches!(part, LinePart::Mention(_)))
}

/// The number on the chat button: unread private lines and lines naming me.
pub fn unread_marks(model: &UiModel, world: &WorldSnapshot) -> usize {
    let window = &model.chat_window;
    let me = world.char.name.as_str();
    let private = world
        .chat_log
        .iter()
        .filter(|line| line.from != me)
        .filter(|line| private_partner(line, me).is_some_and(|partner| !window.has_seen(partner, line.serial)));
    private.count() + window.mentions.len()
}
