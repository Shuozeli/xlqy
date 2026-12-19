//! Once-per-iteration diff of state that many code paths change, and the
//! live push of committed entries to the online session.

use std::collections::BTreeMap;

use xlqy3_shared::models::{PlayerState, TaskLifecycleStatus};
use xlqy3_shared::player_log::{codec, PlayerLogEntry, PlayerLogKind};

/// Net gold changes smaller than this that no typed entry explains are not
/// logged (repairs, small fees); everything with a typed cause always is.
pub(crate) const GOLD_NOTE_MIN: i64 = 100;
/// The equip slot of the active pet (source `m_Equip[9]`).
const PET_SLOT: usize = 9;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TaskMark {
    status: TaskLifecycleStatus,
    cycle: u32,
    completions: u32,
}

/// Connection-local baseline of the watched player state.
#[derive(Debug)]
pub(crate) struct PlayerLogWatch {
    level: u8,
    pet: Option<(String, u8)>,
    dead: bool,
    gold: u64,
    gold_seq: u64,
    task_seq: u64,
    tasks: BTreeMap<String, TaskMark>,
    /// Baseline taken at the first observation: the session's receipt
    /// context is refreshed from the world only once its loop runs.
    assistant_running: Option<bool>,
    pushed_seq: u64,
}

fn pet(player: &PlayerState) -> Option<(String, u8)> {
    let slot = player.inventory.equip.get(PET_SLOT)?.as_ref()?;
    let name = if slot.pet_name.is_empty() {
        slot.name.clone()
    } else {
        slot.pet_name.clone()
    };
    Some((name, slot.pet_level))
}

fn tasks(player: &PlayerState) -> BTreeMap<String, TaskMark> {
    player
        .task_state
        .records
        .iter()
        .map(|(id, record)| {
            let mark = TaskMark {
                status: record.status,
                cycle: record.cycle,
                completions: record.completion_count,
            };
            (id.clone(), mark)
        })
        .collect()
}

impl PlayerLogWatch {
    /// Baseline at session start; entries already in the log count as seen
    /// (the client pages for them).
    pub(crate) fn new(player: &PlayerState) -> Self {
        Self {
            level: player.level,
            pet: pet(player),
            dead: player.dead,
            gold: player.gold,
            gold_seq: player.event_log.last_seq(),
            task_seq: player.task_state.transition_seq,
            tasks: tasks(player),
            assistant_running: None,
            pushed_seq: player.event_log.last_seq(),
        }
    }

    /// Log what changed since the previous call.
    pub(crate) fn observe(&mut self, player: &mut PlayerState) {
        super::log_pending_receipts(player);
        self.observe_level(player);
        self.observe_tasks(player);
        // A death hook that knew the killer already logged this death.
        let logged = player
            .event_log
            .since(self.gold_seq)
            .any(|entry| entry.kind == PlayerLogKind::Died);
        if player.dead && !self.dead && !logged {
            let entry = PlayerLogEntry::died(&player.map);
            super::record(player, entry);
        }
        self.dead = player.dead;
        let context = player.inventory.source_receipt_context;
        let running = context.assistant_running;
        if self
            .assistant_running
            .is_some_and(|before| before != running)
        {
            let entry = if running {
                PlayerLogEntry::assistant(true)
            } else {
                PlayerLogEntry::assistant_stopped(context.assistant_stop_reason)
            };
            super::record(player, entry);
        }
        self.assistant_running = Some(running);
        self.observe_gold(player);
    }

    fn observe_level(&mut self, player: &mut PlayerState) {
        if player.level > self.level {
            let entry = PlayerLogEntry::player_level(self.level, player.level);
            super::record(player, entry);
        }
        self.level = player.level;
        let now = pet(player);
        if let (Some((name, before)), Some((current, after))) = (&self.pet, &now) {
            if name == current && after > before {
                let entry =
                    PlayerLogEntry::pet_level(current, i32::from(*before), i32::from(*after));
                super::record(player, entry);
            }
        }
        self.pet = now;
    }

    fn observe_tasks(&mut self, player: &mut PlayerState) {
        if player.task_state.transition_seq == self.task_seq {
            return;
        }
        self.task_seq = player.task_state.transition_seq;
        let now = tasks(player);
        let mut entries = Vec::new();
        for (id, mark) in &now {
            let previous = self.tasks.get(id);
            let title = player
                .task_state
                .records
                .get(id)
                .map_or(id.as_str(), |record| record.title.as_str());
            let title = if title.is_empty() { id.as_str() } else { title };
            let completed = mark.completions > previous.map_or(0, |p| p.completions)
                || (mark.status == TaskLifecycleStatus::Completed
                    && previous.is_none_or(|p| p.status != TaskLifecycleStatus::Completed));
            if completed {
                entries.push(PlayerLogEntry::quest(false, title));
            }
            let accepted = mark.status == TaskLifecycleStatus::Active
                && previous.is_none_or(|p| {
                    p.status != TaskLifecycleStatus::Active || p.cycle != mark.cycle
                });
            if accepted {
                entries.push(PlayerLogEntry::quest(true, title));
            }
        }
        self.tasks = now;
        for entry in entries {
            super::record(player, entry);
        }
    }

    fn observe_gold(&mut self, player: &mut PlayerState) {
        let delta = i128::from(player.gold) - i128::from(self.gold);
        let explained = i128::from(player.event_log.gold_since(self.gold_seq));
        let unexplained = i64::try_from(delta - explained).unwrap_or(0);
        if unexplained.abs() >= GOLD_NOTE_MIN {
            let entry = PlayerLogEntry::gold_changed(unexplained, player.gold);
            super::record(player, entry);
        }
        self.gold = player.gold;
        self.gold_seq = player.event_log.last_seq();
    }

    /// The `S2cPlayerLogAppend` frame of entries not pushed yet (in-memory
    /// staging mode, used by unit tests without a standalone store).
    #[cfg(test)]
    pub(crate) fn take_append(&mut self, player: &PlayerState) -> Option<Vec<u8>> {
        let frame = codec::append_frame(&player.event_log, self.pushed_seq);
        self.pushed_seq = player.event_log.last_seq();
        frame
    }

    /// Drain newly committed entries from `player.event_log`, append them to
    /// the standalone WAL store, and return the live `S2cPlayerLogAppend`
    /// frame (plus whether any staged entries were drained so the caller can
    /// clear any matching world copy).
    pub(crate) fn flush_to_store(
        &mut self,
        player: &mut PlayerState,
        store: &super::EventLogStore,
    ) -> (Option<Vec<u8>>, bool) {
        let had_entries = !player.event_log.is_empty();
        let staged = player.event_log.drain_entries_after(self.pushed_seq);
        self.pushed_seq = player.event_log.last_seq();
        if staged.is_empty() {
            return (None, had_entries);
        }
        let stamped = store.append_batch(&player.name, staged);
        (codec::append_frame_from_entries(&stamped), true)
    }
}
