//! The quest under way.

use std::collections::HashSet;

use glam::Vec2;
use xlqy_core::{Quest, WorldSnapshot};

use crate::guide::places;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Phase {
    /// Decide after `at_ms`, once the server's quest update is in.
    Decide {
        at_ms: u64,
    },
    Visit(String),
    Talk(String),
    TravelToHunt {
        target: String,
        source: places::Source,
    },
    /// Looking for a monster that lives all over this map.
    Search {
        target: String,
        source: places::Source,
        seen: Vec<Vec2>,
    },
    Hunt {
        target: String,
        source: places::Source,
        started_ms: u64,
        seen_ms: u64,
    },
    /// Hit the monster without 仙侣助手, which went after something else.
    Strike {
        target: String,
        source: places::Source,
        started_ms: u64,
        next_ms: u64,
        /// The monster's life and when it last changed.
        hit: (i64, u64),
    },
    /// Walk up to the animal and use 捕捉宠物 on it.
    Catch {
        target: String,
        source: places::Source,
        tries: u8,
        next_ms: u64,
        seen_ms: u64,
    },
    /// The player's turn; a quest change starts it again.
    Wait,
}

#[derive(Clone, Debug)]
pub(in crate::guide) struct QuestRun {
    pub(in crate::guide) id: String,
    pub(super) title: String,
    /// Quests the player had at the start: a new one is this one's sequel.
    pub(super) known: HashSet<String>,
    pub(super) state: (i32, String, Vec<bool>),
    pub(super) progress: (i64, u64),
    /// No progress counts from here: the first fight for this goal.
    pub(super) hunting_since: Option<u64>,
    /// Where the hunted monster lives; none when it wanders over the map.
    pub(super) home: Option<Vec2>,
    /// 仙侣助手 left this monster alone: it collects things first.
    pub(super) left_alone: Option<String>,
    pub(super) visited: Vec<String>,
    /// The person last sent to, who hands out the next quest.
    pub(super) person: Option<String>,
    /// Who handed this quest out and still has to hear the yes: the next
    /// person says nothing before that.
    pub(super) giver: Option<String>,
    /// The same person, to go back to when the quest names nobody.
    pub(super) from: Option<String>,
    /// The person was asked for the next part of the story.
    pub(super) asked_next: bool,
    /// Everybody was asked a second time.
    pub(super) asked_again: bool,
    pub(in crate::guide) started_assistant: bool,
    pub(super) phase: Phase,
}

impl QuestRun {
    pub(in crate::guide) fn new(quest: &Quest, world: &WorldSnapshot, now_ms: u64) -> Self {
        Self {
            id: quest.id.clone(),
            title: quest.title.clone(),
            known: world.quests.iter().map(|quest| quest.id.clone()).collect(),
            state: quest_state(quest),
            progress: (
                quest.objectives.iter().map(|goal| goal.progress).sum(),
                now_ms,
            ),
            hunting_since: None,
            home: None,
            left_alone: None,
            visited: Vec::new(),
            person: None,
            giver: None,
            from: None,
            asked_next: false,
            asked_again: false,
            started_assistant: false,
            phase: Phase::Decide { at_ms: now_ms },
        }
    }
}

pub(super) fn quest_state(quest: &Quest) -> (i32, String, Vec<bool>) {
    (
        quest.step,
        quest.status.clone(),
        quest.objectives.iter().map(|goal| goal.complete).collect(),
    )
}
