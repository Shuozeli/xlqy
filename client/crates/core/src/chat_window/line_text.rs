//! A chat line cut into the parts the window colours and lets the player
//! click: the speaker's name and the places named in the text.

use super::private_partner;
use crate::chat_route::chat_channel;
use crate::v3_ui::{parse_chat_coords, UiChatCoord};
use crate::ChatLine;

/// Menu.cpp shows world points as `x / 128, y / 64`; so does the minimap.
const CELL: (i32, i32) = (128, 64);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinePart {
    Text(String),
    /// The other person: a click opens the name menu.
    Name(String),
    /// What the speaker shows (`ChatLine::shown`).
    Shown(String),
    /// "@" and my own name: the speaker means me.
    Mention(String),
    /// A place to walk to, in world points.
    Place(UiChatCoord),
}

impl LinePart {
    /// What the player reads for this part.
    pub fn label(&self) -> String {
        match self {
            Self::Text(text) | Self::Name(text) | Self::Shown(text) | Self::Mention(text) => text.clone(),
            Self::Place(place) => place_label(place),
        }
    }
}

/// The text of a line with its places in the numbers of the minimap.
pub fn readable_text(text: &str) -> String {
    let mut parts = Vec::new();
    text_parts(text, "", &mut parts);
    parts.iter().map(LinePart::label).collect()
}

/// What the player reads for a place: the numbers of the minimap.
pub fn place_label(place: &UiChatCoord) -> String {
    format!(
        "{} {},{}",
        crate::i18n::display_name(&place.map_name),
        place.x / CELL.0,
        place.y / CELL.1
    )
}

/// A place as it is sent in a chat line. Clients before 3.0.3 read this form.
pub fn place_text(place: &UiChatCoord) -> String {
    format!("[{} ({}, {})]", place.map_name, place.x, place.y)
}

/// The line after its channel tag.
pub fn line_parts(line: &ChatLine, me: &str) -> Vec<LinePart> {
    let mut parts = Vec::new();
    if line.channel == chat_channel::PRIVATE && line.from == me {
        parts.push(LinePart::Text(crate::tr!("你对").into()));
        parts.push(LinePart::Name(private_partner(line, me).unwrap_or_default().to_owned()));
        parts.push(LinePart::Text(crate::tr!("说：").into()));
    } else if !line.from.is_empty() {
        parts.push(if line.from == me {
            LinePart::Text(line.from.clone())
        } else {
            LinePart::Name(line.from.clone())
        });
        parts.push(LinePart::Text("：".into()));
    }
    parts.extend(body_parts(line, me));
    parts
}

/// What the line says, without who says it.
pub fn body_parts(line: &ChatLine, me: &str) -> Vec<LinePart> {
    let mut parts = Vec::new();
    let me = if line.from == me { "" } else { me };
    let text_parts = |text: &str, parts: &mut Vec<LinePart>| text_parts(text, me, parts);
    let tag = line.shown.as_ref().map(|item| format!("[{}]", item.name));
    match tag.and_then(|tag| Some((line.text.split_once(&tag)?, tag.clone()))) {
        Some(((before, after), tag)) => {
            text_parts(before, &mut parts);
            parts.push(LinePart::Shown(tag));
            text_parts(after, &mut parts);
        }
        None => text_parts(&line.text, &mut parts),
    }
    parts
}

fn text_parts(text: &str, me: &str, parts: &mut Vec<LinePart>) {
    let mut rest = text;
    while let Some((start, end, place)) = next_place(rest) {
        if start > 0 {
            plain_parts(&rest[..start], me, parts);
        }
        parts.push(LinePart::Place(place));
        rest = &rest[end..];
    }
    if !rest.is_empty() {
        plain_parts(rest, me, parts);
    }
}

/// Text without places, with "@me" cut out. `me` may be empty.
fn plain_parts(text: &str, me: &str, parts: &mut Vec<LinePart>) {
    let call = format!("@{me}");
    let mut rest = text;
    while let Some(at) = rest.find(&call).filter(|_| !me.is_empty()) {
        if at > 0 {
            parts.push(LinePart::Text(rest[..at].to_owned()));
        }
        parts.push(LinePart::Mention(call.clone()));
        rest = &rest[at + call.len()..];
    }
    if !rest.is_empty() {
        parts.push(LinePart::Text(rest.to_owned()));
    }
}

/// The first place in `text`: `[地图 (x, y)]` in world points or
/// `地图 x,y` in the numbers of the minimap.
fn next_place(text: &str) -> Option<(usize, usize, UiChatCoord)> {
    [bracketed_place(text), minimap_place(text)]
        .into_iter()
        .flatten()
        .min_by_key(|(start, _, _)| *start)
}

fn bracketed_place(text: &str) -> Option<(usize, usize, UiChatCoord)> {
    let mut from = 0;
    while let Some(open) = text[from..].find('[').map(|at| from + at) {
        let end = open + text[open..].find(']')? + 1;
        if let Some(place) = parse_chat_coords(&text[open..end]).pop() {
            return Some((open, end, place));
        }
        from = open + 1;
    }
    None
}

fn minimap_place(text: &str) -> Option<(usize, usize, UiChatCoord)> {
    for (space, _) in text.match_indices(' ') {
        let map_len: usize = text[..space]
            .chars()
            .rev()
            .take_while(|letter| ('\u{4e00}'..='\u{9fff}').contains(letter))
            .map(char::len_utf8)
            .sum();
        let after = &text[space + 1..];
        let Some((x, rest)) = leading_number(after) else {
            continue;
        };
        let Some((y, rest)) = rest.strip_prefix(',').and_then(leading_number) else {
            continue;
        };
        if map_len == 0 {
            continue;
        }
        let place = UiChatCoord {
            map_name: text[space - map_len..space].to_owned(),
            x: x * CELL.0 + CELL.0 / 2,
            y: y * CELL.1 + CELL.1 / 2,
        };
        return Some((space - map_len, text.len() - rest.len(), place));
    }
    None
}

/// Up to four digits; a longer number is no place on a map.
fn leading_number(text: &str) -> Option<(i32, &str)> {
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    let number = (1..=4).contains(&digits).then(|| text[..digits].parse().ok())??;
    Some((number, &text[digits..]))
}
