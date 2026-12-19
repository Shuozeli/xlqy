//! Wrapper around `World::task_dialogues` that tracks a monotonic epoch bumped
//! only when a dialogue's `source_sleep_deadline` or `screen_fade_deadline`
//! actually changes. This lets session loops skip polling `World` in
//! `SessionHandler::timers()` on every turn.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use crate::task_ir::TaskDialogueSession;

static DIALOGUE_TIMER_EPOCH: AtomicU64 = AtomicU64::new(1);

/// Monotonic generation bumped only when any player's sleep/fade deadline
/// changes.
pub(crate) fn timer_epoch() -> u64 {
    DIALOGUE_TIMER_EPOCH.load(Ordering::Acquire)
}

fn bump_epoch() {
    DIALOGUE_TIMER_EPOCH.fetch_add(1, Ordering::Release);
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct DialogueDeadlines {
    sleep: Option<Instant>,
    fade: Option<Instant>,
}

impl DialogueDeadlines {
    const NONE: Self = Self {
        sleep: None,
        fade: None,
    };

    fn of(dialogue: Option<&TaskDialogueSession>) -> Self {
        Self {
            sleep: dialogue.and_then(TaskDialogueSession::source_sleep_deadline),
            fade: dialogue.and_then(TaskDialogueSession::screen_fade_deadline),
        }
    }
}

#[derive(Default)]
pub struct TaskDialogues {
    entries: HashMap<String, TaskDialogueSession>,
    committed: HashMap<String, DialogueDeadlines>,
    dirty_keys: Vec<String>,
}

impl TaskDialogues {
    pub fn new() -> Self {
        Self::default()
    }

    fn mark_dirty(&mut self, key: &str) {
        if !self.dirty_keys.iter().any(|existing| existing == key) {
            self.dirty_keys.push(key.to_owned());
        }
    }

    fn sync_key(&mut self, key: &str) -> bool {
        let current = DialogueDeadlines::of(self.entries.get(key));
        let previous = if current == DialogueDeadlines::NONE {
            self.committed.remove(key).unwrap_or(DialogueDeadlines::NONE)
        } else {
            self.committed
                .insert(key.to_owned(), current)
                .unwrap_or(DialogueDeadlines::NONE)
        };
        current != previous
    }

    /// Compare all keys borrowed mutably since the last flush and bump
    /// `DIALOGUE_TIMER_EPOCH` at most once if any sleep/fade deadline changed.
    pub(crate) fn flush_epoch(&mut self) {
        if self.dirty_keys.is_empty() {
            return;
        }
        let keys = std::mem::take(&mut self.dirty_keys);
        let mut changed = false;
        for key in keys {
            changed |= self.sync_key(&key);
        }
        if changed {
            bump_epoch();
        }
    }

    pub fn get_mut(&mut self, key: &str) -> Option<&mut TaskDialogueSession> {
        if !self.entries.contains_key(key) {
            return None;
        }
        self.mark_dirty(key);
        self.entries.get_mut(key)
    }

    pub fn insert(
        &mut self,
        key: String,
        value: TaskDialogueSession,
    ) -> Option<TaskDialogueSession> {
        let previous = self.entries.insert(key.clone(), value);
        if self.sync_key(&key) {
            bump_epoch();
        }
        previous
    }

    pub fn remove(&mut self, key: &str) -> Option<TaskDialogueSession> {
        let previous = self.entries.remove(key);
        if self.sync_key(key) {
            bump_epoch();
        }
        previous
    }

    pub fn rekey(&mut self, old_name: &str, new_name: &str) {
        if let Some(value) = self.entries.remove(old_name) {
            self.entries.insert(new_name.to_string(), value);
            let old_changed = self.sync_key(old_name);
            let new_changed = self.sync_key(new_name);
            if old_changed || new_changed {
                bump_epoch();
            }
        }
    }
}

impl std::ops::Deref for TaskDialogues {
    type Target = HashMap<String, TaskDialogueSession>;
    fn deref(&self) -> &Self::Target {
        &self.entries
    }
}

/// Both dialogue wall-clock timer deadlines fetched in a single world lease.
pub(crate) async fn next_deadlines(
    world: &crate::world::SharedWorld,
    player_name: &str,
) -> (Option<Instant>, Option<Instant>) {
    let job_world = world.lease().await;
    let dialogue = job_world.task_dialogues.get(player_name);
    (
        dialogue.and_then(TaskDialogueSession::source_sleep_deadline),
        dialogue.and_then(TaskDialogueSession::screen_fade_deadline),
    )
}
