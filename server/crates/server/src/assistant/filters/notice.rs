//! What the player reads when the monster filter leaves nothing to fight.
//! Without these lines an assistant that only walks looks broken.
use std::collections::BTreeSet;

use super::super::reminder::{Pace, Reminder};
use xlqy3_shared::models::{StoredAssistantActivityKind, StoredAssistantConfig};

/// Monsters stand around for this long, all of them left out by the filter.
const PACE: Pace = Pace {
    after: 10_000,
    again: 300_000,
};

/// Whether to tell the player that the filter leaves out every monster near.
#[derive(Debug, Clone, Default)]
pub(crate) struct FilteredOut(Reminder);

impl FilteredOut {
    pub(crate) fn observe(&mut self, run_id: u64, now_ms: u64, only_filtered: bool) {
        self.0.observe(run_id, now_ms, only_filtered, PACE);
    }

    pub(crate) fn take(&mut self) -> Option<String> {
        self.0.take().then(|| {
            xlqy3_shared::tr!("仙侣助手：附近的怪都被「过滤助手」挡住了，所以只跑不打。请检查打怪过滤的名单和怪物颜色。").to_owned()
        })
    }
}

/// One line per name on the monster list that no monster has. `known` are the
/// names of all monsters.
pub(crate) fn unknown_name_lines<'a>(
    config: &StoredAssistantConfig,
    known: impl Iterator<Item = &'a str>,
) -> Vec<String> {
    let listed: BTreeSet<&str> = config
        .activities
        .iter()
        .filter(|activity| activity.enabled && activity.kind == StoredAssistantActivityKind::Combat)
        .filter(|activity| activity.filter.name_filter_enabled == Some(true))
        .flat_map(|activity| &activity.filter.include_exact_names)
        .map(String::as_str)
        .filter(|name| !name.is_empty())
        .collect();
    if listed.is_empty() {
        return Vec::new();
    }
    let known: BTreeSet<&str> = known.collect();
    listed
        .into_iter()
        .filter(|name| !known.contains(name))
        .map(|name| match known.iter().find(|other| is_one_character_off(name, other)) {
            Some(meant) => xlqy3_shared::tr!(
                "仙侣助手：打怪过滤里的「{}」没有这种怪，是不是「{}」？名字要一字不差。",
                name,
                meant
            ),
            None => xlqy3_shared::tr!(
                "仙侣助手：打怪过滤里的「{}」没有这种怪，名字要一字不差。",
                name
            ),
        })
        .collect()
}

/// The same name but for one wrong, missing or extra character.
fn is_one_character_off(typed: &str, name: &str) -> bool {
    let typed: Vec<char> = typed.trim().chars().collect();
    let name: Vec<char> = name.chars().collect();
    let same_start = typed.iter().zip(&name).take_while(|(a, b)| a == b).count();
    let same_end = typed.iter().rev().zip(name.iter().rev()).take_while(|(a, b)| a == b).count();
    let longer = typed.len().max(name.len());
    // A two-character name with one wrong character says nothing.
    longer >= 3 && typed.len().abs_diff(name.len()) <= 1 && same_start + same_end + 1 >= longer
}

#[cfg(test)]
#[path = "notice_tests.rs"]
mod tests;
