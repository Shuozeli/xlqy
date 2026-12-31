//! "@name" in the line being written.
use crate::chat_route::{routes_to, ChatRoute};
use crate::{UiModel, WorldSnapshot};

/// How many names are offered at once.
const OFFERED: usize = 8;

/// Where the "@…" at the end of the draft begins, while its name is still
/// being written: a space ends it.
fn open_mention(draft: &str) -> Option<usize> {
    let at = draft.rfind('@')?;
    (!draft[at..].contains(char::is_whitespace)).then_some(at)
}

/// The names to choose from while "@…" is being written: who spoke last
/// first (the lines of the last days too), then the team and the friends on
/// line.
pub fn mention_choices(model: &UiModel, world: &WorldSnapshot) -> Vec<String> {
    let draft = model.chat_draft.as_str();
    let Some(at) = open_mention(draft) else {
        return Vec::new();
    };
    let wanted = &draft[at + 1..];
    let me = world.char.name.as_str();
    let past = model.chat_window.history.past(me).rev().map(|past| &past.line);
    let speakers = world
        .chat_log
        .iter()
        .rev()
        .chain(past)
        .filter(|line| routes_to(line, ChatRoute::ChatWindow))
        .map(|line| line.from.as_str());
    let team = world.team.members.iter().map(|member| member.name.as_str());
    let friends = world.friends.iter().filter(|friend| friend.online).map(|friend| friend.name.as_str());
    let mut names: Vec<String> = Vec::new();
    for name in speakers.chain(team).chain(friends) {
        let fits = !name.is_empty() && name != me && name != wanted && name.contains(wanted);
        if fits && !names.iter().any(|known| known == name) {
            names.push(name.to_owned());
            if names.len() == OFFERED {
                break;
            }
        }
    }
    names
}

/// The draft with "@name " at its end, in place of the "@…" begun there.
pub fn with_mention(draft: &str, name: &str) -> String {
    let kept = &draft[..open_mention(draft).unwrap_or(draft.len())];
    format!("{kept}@{name} ")
}
