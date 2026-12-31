//! The people a quest step means but its script does not list.
//!
//! `npc_names` is what the task window turns into a line one can click. Most
//! main-quest scripts leave it empty and only colour the name in the text
//! (「回去向<color=10,250,200>苦道人</color>复命」), so the player had nothing
//! to click. At load the marked people are added behind the listed ones.

use serde::Deserialize;
use std::collections::{BTreeSet, HashMap};
use xlqy3_shared::models::{PlayerState, TaskLifecycleRecord, TaskLifecycleStatus};

use super::SourceTask;

/// The prologue: its text sends the player to 韩闯, it has no requirement text,
/// and it stays in the log for the whole first chapter.
pub(super) const PROLOGUE: &str = xlqy3_shared::tr!("序言");

/// Somebody a map places.
#[derive(Deserialize)]
pub(super) struct Placement {
    name: String,
    interaction: String,
}

/// Everybody who stands somewhere, and whether one can talk to them.
struct People(HashMap<String, bool>);

impl People {
    fn of(placements: impl Iterator<Item = Placement>) -> Self {
        let mut people = HashMap::new();
        for placement in placements {
            *people.entry(placement.name).or_default() |= placement.interaction == "Talk";
        }
        Self(people)
    }

    /// The people `text` marks by a colour or by a cell behind the name, in
    /// reading order.
    fn marked<'a>(&'a self, text: &str) -> Vec<&'a str> {
        let glyphs = glyphs(text);
        let mut found = Vec::new();
        let mut at = 0;
        while at < glyphs.len() {
            let rest: String = glyphs[at..].iter().take(16).map(|glyph| glyph.0).collect();
            // 冯老伯 is not 老伯: the longest name counts.
            let Some((name, talks)) = self
                .0
                .iter()
                .filter(|(name, _)| rest.starts_with(name.as_str()))
                .max_by_key(|(name, _)| name.len())
            else {
                at += 1;
                continue;
            };
            let end = at + name.chars().count();
            let behind = &rest[name.len()..];
            let marked = glyphs[at].1 || behind.starts_with(['[', '［', '(']);
            // 「苦道人的师父弦真」 is about 弦真.
            let explains = behind.starts_with(['的', '师']);
            if *talks && marked && !explains && !found.contains(&name.as_str()) {
                found.push(name.as_str());
            }
            at = end;
        }
        found
    }
}

/// The shown characters, each with whether it is coloured.
fn glyphs(text: &str) -> Vec<(char, bool)> {
    let mut out = Vec::new();
    let mut coloured = false;
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        out.extend(rest[..start].chars().map(|glyph| (glyph, coloured)));
        let Some(end) = rest[start..].find('>') else {
            return out;
        };
        let tag = &rest[start + 1..start + end];
        coloured = tag.starts_with("color=") || (coloured && tag != "/color");
        rest = &rest[start + end + 1..];
    }
    out.extend(rest.chars().map(|glyph| (glyph, coloured)));
    out
}

/// Adds the marked people of every requirement text to its step. Returns whom
/// the prologue sends the player to.
pub(super) fn complete(
    tasks: &mut HashMap<String, SourceTask>,
    placements: impl Iterator<Item = Placement>,
) -> Vec<String> {
    let people = People::of(placements);
    for step in tasks.values_mut().flat_map(|task| &mut task.steps) {
        // 「柳老爷的信物」 is an item, whoever's name is in it.
        let items: BTreeSet<&str> = step.requirements.iter().map(|row| row.name.as_str()).collect();
        for name in people.marked(&step.requirement_text) {
            let in_item = items.iter().any(|item| item.contains(name) && *item != name);
            if !in_item && !step.npc_names.iter().any(|known| known == name) {
                step.npc_names.push(name.to_owned());
            }
        }
    }
    let first = tasks.get(PROLOGUE).and_then(|task| task.steps.first());
    first
        .map(|step| people.marked(&step.description))
        .unwrap_or_default()
        .into_iter()
        .map(str::to_owned)
        .collect()
}

/// Whether the prologue may name its people. The phone shows the first quest
/// that names somebody or has something to kill or collect, and the prologue is
/// sent last (see [`prologue_last`]): only a quest with neither would lose its
/// place to it.
pub(super) fn hides_nobody(
    player: &PlayerState,
    shows: impl Fn(&TaskLifecycleRecord) -> bool,
) -> bool {
    player.task_state.records.values().all(|record| {
        record.id == PROLOGUE
            || record.status != TaskLifecycleStatus::Active
            || shows(record)
    })
}

/// The prologue stays in the log for the whole first chapter; what there is to
/// do now comes before it.
pub(crate) fn prologue_last(records: &mut [TaskLifecycleRecord]) {
    records.sort_by_key(|record| record.id == PROLOGUE);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn people(rows: &[(&str, bool)]) -> People {
        People(rows.iter().map(|&(name, talks)| (name.to_owned(), talks)).collect())
    }

    #[test]
    fn only_marked_people_one_can_talk_to_are_named() {
        // Arrange
        let people = people(&[("苦道人", true), ("韩闯", true), ("土婆婆", true), ("野狗", false)]);
        let text = "杀<color=1,2,3>野狗</color>，找韩闯[30,143]和<color=1,2,3>苦道人</color>，别管土婆婆";

        // Act
        let found = people.marked(text);

        // Assert
        assert_eq!(found, ["韩闯", "苦道人"]);
    }

    #[test]
    fn the_longest_name_counts_and_who_only_explains_somebody_does_not() {
        // Arrange
        let people = people(&[("老伯", true), ("冯老伯", true), ("苦道人", true), ("弦真君", true)]);
        let text = "<color=1,2,3>冯老伯</color>说去找<color=1,2,3>苦道人</color>的师父<color=1,2,3>弦真君</color>";

        // Act
        let found = people.marked(text);

        // Assert
        assert_eq!(found, ["冯老伯", "弦真君"]);
    }
}
