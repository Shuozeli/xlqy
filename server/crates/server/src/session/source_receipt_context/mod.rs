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
use xlqy3_shared::models::{PlayerState, SourceReceiptContext};

#[cfg(test)]
mod tests;

static ASSISTANT_CONTEXT_EPOCH: AtomicU64 = AtomicU64::new(1);

/// Monotonic generation bumped on every mutable access to `World::assistant_runtimes`.
/// Allows `SessionLoopHooks::before_event` to skip `world.lease()` when no
/// assistant runtime changed since the previous turn.
pub(crate) fn current_epoch() -> u64 {
    ASSISTANT_CONTEXT_EPOCH.load(Ordering::Acquire)
}

fn bump_epoch() {
    ASSISTANT_CONTEXT_EPOCH.fetch_add(1, Ordering::Release);
}

/// Wrapper around `HashMap<String, crate::assistant::Runtime>` that bumps
/// `ASSISTANT_CONTEXT_EPOCH` on every mutation so sessions never need to
/// acquire a `world.lease()` just to poll unchanged assistant state.
#[derive(Debug, Default)]
pub(crate) struct AssistantRuntimes(HashMap<String, crate::assistant::Runtime>);

impl AssistantRuntimes {
    pub(crate) fn new() -> Self {
        Self(HashMap::new())
    }

    pub(crate) fn get(&self, key: &str) -> Option<&crate::assistant::Runtime> {
        self.0.get(key)
    }

    pub(crate) fn get_mut(&mut self, key: &str) -> Option<&mut crate::assistant::Runtime> {
        bump_epoch();
        self.0.get_mut(key)
    }

    pub(crate) fn insert(
        &mut self,
        key: String,
        value: crate::assistant::Runtime,
    ) -> Option<crate::assistant::Runtime> {
        bump_epoch();
        self.0.insert(key, value)
    }

    pub(crate) fn remove(&mut self, key: &str) -> Option<crate::assistant::Runtime> {
        bump_epoch();
        self.0.remove(key)
    }

    pub(crate) fn entry(
        &mut self,
        key: String,
    ) -> std::collections::hash_map::Entry<'_, String, crate::assistant::Runtime> {
        bump_epoch();
        self.0.entry(key)
    }

    pub(crate) fn rekey(&mut self, old_name: &str, new_name: &str) {
        if let Some(value) = self.0.remove(old_name) {
            bump_epoch();
            self.0.insert(new_name.to_string(), value);
        }
    }
}

impl std::ops::Deref for AssistantRuntimes {
    type Target = HashMap<String, crate::assistant::Runtime>;
    fn deref(&self) -> &Self::Target {
        &self.0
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
    refresh_locked(&world, player);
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
