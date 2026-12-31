//! What never leaves the phone, also when it hides in the words of an error:
//! passwords, tokens, accounts, addresses, chat and the names of characters.

use crate::runtime::inbox::FBS_WORLD;
use crate::ui::WorldSnapshot;

const NOTE_CHARS: usize = 200;
const REDACTED: &str = "[redacted]";
const NAME: &str = "[name]";
/// `key=value`, `key: value` and `"key":"value"` lose the value.
const SECRET_KEYS: [&str; 13] = [
    "account", "password", "passwd", "pwd", "char", "character", "token", "login", "authorization",
    "cookie", "secret", "账号", "密码",
];
/// Quoted words that are the language's own.
const PLAIN_WORDS: [&str; 6] =
    ["Option::unwrap()", "Result::unwrap()", "None", "Nil", "Dictionary", "Array"];

/// The names and words this phone knows to be a player's.
#[derive(Clone, Debug, Default)]
pub(super) struct Known {
    names: Vec<String>,
    chat: Vec<String>,
}

impl Known {
    pub fn of(world: &WorldSnapshot) -> Self {
        let mut names = vec![world.char.name.clone(), world.trade.partner.clone(), world.trade.former_partner.clone()];
        names.push(world.team.leader.clone());
        names.extend(world.entities.iter().filter(|e| e.kind == "player" || e.kind == "pet").map(|e| e.name.clone()));
        names.extend(world.nearby.iter().map(|player| player.name.clone()));
        names.extend(world.team.members.iter().map(|member| member.name.clone()));
        names.extend(world.guild.members.iter().map(|member| member.name.clone()));
        for list in [&world.friends, &world.enemies, &world.blocked] {
            names.extend(list.iter().map(|friend| friend.name.clone()));
        }
        names.extend(world.pending_team_invitations.iter().map(|asked| asked.leader.clone()));
        names.extend(world.pending_team_applications.iter().map(|asked| asked.applicant.clone()));
        names.extend(world.pending_friend_invitations.iter().map(|asked| asked.requester.clone()));
        names.extend(world.pending_trade_invitations.iter().map(|asked| asked.requester_name.clone()));
        let spoken = world.chat_log.iter().filter(|line| !line.from.is_empty());
        let mut chat = Vec::new();
        for line in spoken {
            names.extend([line.from.clone(), line.to.clone()]);
            chat.push(line.text.trim().to_owned());
        }
        // One sign is no name to look for; a name in a longer one goes last.
        names.retain(|name| name.chars().count() > 1);
        names.sort_by_key(|name| std::cmp::Reverse(name.len()));
        names.dedup();
        chat.retain(|text| text.chars().count() > 1);
        Self { names, chat }
    }

    /// `None`: another thread, or this one, is changing the world.
    pub fn try_now() -> Option<Self> {
        let world = match FBS_WORLD.try_lock() {
            Ok(world) => world,
            Err(std::sync::TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => return None,
        };
        Some(world.as_ref().map(Self::of).unwrap_or_default())
    }

    pub fn now() -> Self {
        let world = FBS_WORLD.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        world.as_ref().map(Self::of).unwrap_or_default()
    }
}

/// A note as it goes into a report.
pub(super) fn note_text(raw: &str, known: &Known) -> String {
    error_text(raw, known).chars().take(NOTE_CHARS).collect()
}

/// The words of an error: what kind it is and where. A value it quotes, or
/// words in another script than the program's own, may come from the server.
pub(super) fn error_text(raw: &str, known: &Known) -> String {
    without_values(&text(raw, known))
}

fn without_values(raw: &str) -> String {
    const VALUE: char = '…';
    let mut out = String::with_capacity(raw.len());
    let mut before = ' ';
    let mut rest = raw;
    while let Some(c) = rest.chars().next() {
        let tail = &rest[c.len_utf8()..];
        if matches!(c, '\'' | '"' | '`') && !before.is_alphanumeric() {
            // A quote without an end hides all the rest.
            let end = closing(tail, c).unwrap_or(tail.len());
            let inside = &tail[..end];
            if PLAIN_WORDS.contains(&inside) {
                out.push_str(inside);
            } else {
                out.push(VALUE);
            }
            rest = tail.get(end + 1..).unwrap_or_default();
            before = c;
            continue;
        }
        if c.is_ascii() {
            out.push(c);
        } else if !out.ends_with(VALUE) {
            out.push(VALUE);
        }
        before = c;
        rest = tail;
    }
    out
}

/// Where the quote ends: `'` inside a word is none.
fn closing(tail: &str, quote: char) -> Option<usize> {
    tail.match_indices(quote)
        .map(|(at, _)| at)
        .find(|at| !tail[at + 1..].starts_with(char::is_alphanumeric))
}

/// Any words without the private parts.
fn text(raw: &str, known: &Known) -> String {
    let mut out = paths(&pairs(&crate::client_log::without_secrets(raw)));
    for name in &known.names {
        out = out.replace(name.as_str(), NAME);
    }
    for words in &known.chat {
        out = out.replace(words.as_str(), REDACTED);
    }
    out
}

/// The name in a home folder, and what a player calls the files of the phone.
fn paths(line: &str) -> String {
    let mut out = line.to_owned();
    for (folder, ends) in [
        ("/Users/", "/ \"'"),
        ("/home/", "/ \"'"),
        ("\\Users\\", "\\ \"'"),
        ("/storage/", "\"')"),
        ("/sdcard/", "\"')"),
    ] {
        let mut from = 0;
        while let Some(at) = out[from..].find(folder) {
            let start = from + at + folder.len();
            let end = out[start..].find(|c| ends.contains(c)).map_or(out.len(), |len| start + len);
            out.replace_range(start..end, REDACTED);
            from = start + REDACTED.len();
        }
    }
    out
}

fn pairs(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(at) = rest.find(['=', ':']) {
        let (head, tail) = rest.split_at(at + 1);
        out.push_str(head);
        let key = head[..at].trim_end_matches(['"', '\'', ' ']);
        let key = key.rsplit(|c: char| !c.is_alphanumeric()).next().unwrap_or_default();
        let secret = SECRET_KEYS.iter().any(|known| key.to_ascii_lowercase().ends_with(known));
        rest = tail;
        if secret {
            let value = tail.trim_start_matches([' ', '"', '\'']);
            let end = value.find([' ', '&', '"', '\'', ',', ';', '}', '\n']).unwrap_or(value.len());
            if end > 0 {
                out.push_str(&tail[..tail.len() - value.len()]);
                out.push_str(REDACTED);
                rest = &value[end..];
            }
        }
    }
    out.push_str(rest);
    out
}
