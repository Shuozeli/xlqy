//! Refresh the owner session's `RecvSpcGetItem` overflow mirror.
//!
//! Item receipts run deep inside shop, task, death-script, pickup and global
//! grant transactions that only see `player.inventory`. The owner session
//! refreshes this mirror before it processes each socket, channel, map or
//! timer event, so every receipt sees the assistant/lock state that was
//! current when the event began (the source client reads `IsRunning()` at
//! receipt time; start/stop are separate events).
use crate::assistant::Phase;
use crate::world::{SharedWorld, World};
use xlqy3_shared::models::{PlayerState, SourceReceiptContext};

#[cfg(test)]
mod tests;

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
