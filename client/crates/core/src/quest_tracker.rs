//! The accepted quests on the HUD: what to do next and where that is. A
//! newcomer who has none sees whom to ask first.

use crate::wayfinding::{LinkTarget, QuestText};
use crate::world::{AscensionClass, Quest, WorldSnapshot};

/// The first quest a newcomer is sent to, and who gives it.
const FIRST_QUEST: &str = "【启缘篇】消灭害虫";
const FIRST_GIVER: &str = "严老汉";
/// Whoever is stronger has found the way.
const NEWCOMER_BELOW: i64 = 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackedQuest {
    pub title: String,
    /// 「花蝴蝶 3/20」, 「去找严老汉」 or the step's own words.
    pub goal: String,
    /// Every goal is met; the person is waiting.
    pub ready: bool,
    /// Where a click leads; `None`: nowhere, the quest window tells more.
    pub link: Option<LinkTarget>,
}

/// The accepted quests that say what to do, the latest first.
pub fn tracked_quests(world: &WorldSnapshot) -> Vec<TrackedQuest> {
    world
        .quests
        .iter()
        .rev()
        .filter(|quest| !quest.activity && quest.status == "进行中")
        .filter_map(tracked)
        .collect()
}

/// 「找严老汉，消灭害虫」, for a newcomer without any quest.
pub fn newcomer_tip(world: &WorldSnapshot) -> Option<TrackedQuest> {
    let newcomer = (1..NEWCOMER_BELOW).contains(&world.char.level)
        && matches!(world.char.asc_class, AscensionClass::Unspecified | AscensionClass::Mortal);
    let known = world.quests.iter().any(|quest| quest.id == FIRST_QUEST);
    if !newcomer || known || !tracked_quests(world).is_empty() {
        return None;
    }
    let text = QuestText { quest: FIRST_QUEST, npc: FIRST_GIVER, ..QuestText::default() };
    Some(TrackedQuest {
        title: crate::tr!("消灭害虫").to_owned(),
        goal: go_and_find(FIRST_GIVER),
        ready: false,
        link: Some(text.objective(FIRST_GIVER)?),
    })
}

fn go_and_find(name: &str) -> String {
    crate::tr!("去找{}", crate::i18n::display_name(name))
}

/// `None` for the story's prologues, which leave nothing to do.
fn tracked(quest: &Quest) -> Option<TrackedQuest> {
    let text = QuestText {
        quest: &quest.id,
        npc: &quest.npc,
        requirement: &quest.text,
        description: &quest.description,
    };
    let row = |goal, link| TrackedQuest {
        title: quest.title.clone(),
        goal,
        ready: !quest.objectives.is_empty() && quest.objectives.iter().all(|goal| goal.complete),
        link,
    };
    if let Some(open) = quest.objectives.iter().find(|goal| !goal.complete) {
        let link = text.objective(&open.target).or_else(|| text.people().into_iter().next());
        let name = crate::i18n::display_name(&open.target);
        return Some(row(format!("{name} {}/{}", open.progress, open.required), link));
    }
    if let Some((name, link)) = text.named().into_iter().next() {
        return Some(row(go_and_find(name), link));
    }
    let words: String =
        text.requirement_lines().into_iter().flatten().map(|run| run.text).collect();
    (!words.trim().is_empty()).then(|| row(words.trim().to_owned(), text.links().into_iter().next()))
}

#[cfg(test)]
#[path = "quest_tracker_tests.rs"]
mod tests;
