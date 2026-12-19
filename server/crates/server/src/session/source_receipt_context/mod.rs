//! Refresh the owner session's `RecvSpcGetItem` overflow mirror.
//!
//! Item receipts run deep inside shop, task, death-script, pickup and global
//! grant transactions that only see `player.inventory`. The owner session
//! refreshes this mirror before it processes each socket, channel, map or
//! timer event, so every receipt sees the assistant/lock state that was
//! current when the event began (the source client reads `IsRunning()` at
//! receipt time; start/stop are separate events).
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::assistant::Phase;
use crate::world::{SharedWorld, World};
use xlqy3_shared::models::{AssistantRuntimeStopReason, PlayerState, SourceReceiptContext};

#[cfg(test)]
mod tests;

static ASSISTANT_CONTEXT_EPOCH: AtomicU64 = AtomicU64::new(1);

/// Monotonic generation bumped only when a player's receipt-context projection
/// (`assistant_running`, `assistant_stop_reason`) actually changes.
/// Allows `SessionLoopHooks::before_event` to skip `world.lease()` when no
/// assistant transitioned state since the previous turn.
pub(crate) fn current_epoch() -> u64 {
    ASSISTANT_CONTEXT_EPOCH.load(Ordering::Acquire)
}

fn bump_epoch() {
    ASSISTANT_CONTEXT_EPOCH.fetch_add(1, Ordering::Release);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ContextSnapshot {
    assistant_running: bool,
    assistant_stop_reason: AssistantRuntimeStopReason,
}

impl ContextSnapshot {
    const DEFAULT: Self = Self {
        assistant_running: false,
        assistant_stop_reason: AssistantRuntimeStopReason::None,
    };

    fn of(runtime: Option<&crate::assistant::Runtime>) -> Self {
        let assistant_running = runtime.is_some_and(|runtime| runtime.phase != Phase::Idle);
        let assistant_stop_reason = runtime
            .filter(|_| !assistant_running)
            .map(|runtime| runtime.presented_stop_reason())
            .unwrap_or_default();
        Self {
            assistant_running,
            assistant_stop_reason,
        }
    }
}

/// Wrapper around `HashMap<String, crate::assistant::Runtime>` that returns
/// plain `&mut Runtime` borrows and checks on `flush_epoch()` (called in
/// `World::deliver_map_events` after every owner access) whether any mutated
/// player's `(assistant_running, assistant_stop_reason)` actually changed.
#[derive(Debug, Default)]
pub(crate) struct AssistantRuntimes {
    entries: HashMap<String, crate::assistant::Runtime>,
    committed: HashMap<String, ContextSnapshot>,
    dirty_keys: Vec<String>,
}

impl AssistantRuntimes {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    fn mark_dirty(&mut self, key: &str) {
        if !self.dirty_keys.iter().any(|existing| existing == key) {
            self.dirty_keys.push(key.to_owned());
        }
    }

    fn sync_key(&mut self, key: &str) -> bool {
        let current = ContextSnapshot::of(self.entries.get(key));
        let previous = if current == ContextSnapshot::DEFAULT {
            self.committed.remove(key).unwrap_or(ContextSnapshot::DEFAULT)
        } else {
            self.committed
                .insert(key.to_owned(), current)
                .unwrap_or(ContextSnapshot::DEFAULT)
        };
        current != previous
    }

    /// Compare all keys borrowed mutably since the last flush and bump
    /// `ASSISTANT_CONTEXT_EPOCH` at most once if any projection changed.
    /// Returns whether the epoch was bumped.
    pub(crate) fn flush_epoch(&mut self) -> bool {
        if self.dirty_keys.is_empty() {
            return false;
        }
        let keys = std::mem::take(&mut self.dirty_keys);
        let mut changed = false;
        for key in keys {
            changed |= self.sync_key(&key);
        }
        if changed {
            bump_epoch();
        }
        changed
    }

    pub(crate) fn get(&self, key: &str) -> Option<&crate::assistant::Runtime> {
        self.entries.get(key)
    }

    pub(crate) fn get_mut(&mut self, key: &str) -> Option<&mut crate::assistant::Runtime> {
        if !self.entries.contains_key(key) {
            return None;
        }
        self.mark_dirty(key);
        self.entries.get_mut(key)
    }

    pub(crate) fn insert(
        &mut self,
        key: String,
        value: crate::assistant::Runtime,
    ) -> Option<crate::assistant::Runtime> {
        let previous = self.entries.insert(key.clone(), value);
        if self.sync_key(&key) {
            bump_epoch();
        }
        previous
    }

    pub(crate) fn remove(&mut self, key: &str) -> Option<crate::assistant::Runtime> {
        let previous = self.entries.remove(key);
        if self.sync_key(key) {
            bump_epoch();
        }
        previous
    }

    pub(crate) fn entry(
        &mut self,
        key: String,
    ) -> std::collections::hash_map::Entry<'_, String, crate::assistant::Runtime> {
        self.mark_dirty(&key);
        self.entries.entry(key)
    }

    pub(crate) fn rekey(&mut self, old_name: &str, new_name: &str) {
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

impl std::ops::Deref for AssistantRuntimes {
    type Target = HashMap<String, crate::assistant::Runtime>;
    fn deref(&self) -> &Self::Target {
        &self.entries
    }
}

pub(crate) async fn refresh(world: &SharedWorld, player: &mut PlayerState) {
    // Runs on every turn of a session; a job copies the whole character.
    if player.inventory.source_receipt_context == context(&*world.lease().await, player) {
        return;
    }
    crate::session::world_job::run(world, player, |job_world, job_player| {
        crate::session::world_job::with_player(job_world, job_player, |job_world, player| {
            refresh_in(job_world, player)
        })
    })
    .await
}

/// [`refresh`] on the world itself (inside a world job).
pub(crate) fn refresh_in(world: &mut crate::world::World, player: &mut PlayerState) {
    refresh_locked(world, player);
}

pub(crate) fn refresh_locked(world: &World, player: &mut PlayerState) {
    player.inventory.source_receipt_context = context(world, player);
}

fn context(world: &World, player: &PlayerState) -> SourceReceiptContext {
    let runtime = world.assistant_runtimes.get(&player.name);
    let assistant_running = runtime.is_some_and(|runtime| runtime.phase != Phase::Idle);
    let assistant_stop_reason = runtime
        .filter(|_| !assistant_running)
        .map(|runtime| runtime.presented_stop_reason())
        .unwrap_or_default();
    SourceReceiptContext {
        assistant_running,
        item_lock: player.item_lock,
        assistant_stop_reason,
    }
}
