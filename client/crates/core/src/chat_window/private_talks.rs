use super::ChatWindow;
use crate::chat_route::chat_channel;
use crate::ChatLine;

/// One person the player has private lines with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrivateTalk {
    pub name: String,
    /// Lines from this person the player has not looked at.
    pub unread: usize,
}

/// The other side of a private line, whoever of the two wrote it.
pub fn private_partner<'a>(line: &'a ChatLine, me: &str) -> Option<&'a str> {
    if line.channel != chat_channel::PRIVATE {
        return None;
    }
    let partner = if line.from == me { &line.to } else { &line.from };
    (!partner.is_empty()).then_some(partner.as_str())
}

/// Everybody the log and the last days hold private lines with, the latest
/// talk first.
pub fn private_talks(log: &[ChatLine], me: &str, window: &ChatWindow) -> Vec<PrivateTalk> {
    let mut talks: Vec<PrivateTalk> = Vec::new();
    for line in log.iter().rev() {
        let Some(name) = private_partner(line, me) else {
            continue;
        };
        let unread = usize::from(line.from != me && !window.has_seen(name, line.serial));
        match talks.iter_mut().find(|talk| talk.name == name) {
            Some(talk) => talk.unread += unread,
            None => talks.push(PrivateTalk { name: name.to_owned(), unread }),
        }
    }
    for past in window.history.past(me).rev() {
        let Some(name) = private_partner(&past.line, me) else {
            continue;
        };
        if talks.iter().all(|talk| talk.name != name) {
            talks.push(PrivateTalk { name: name.to_owned(), unread: 0 });
        }
    }
    talks
}
