//! Checkpoint saves: every connected session writes what its disconnect
//! save would write, now, and stays connected.
//!
//! The embedded single-player server on Android (`crate::embedded`) asks
//! for one when the app goes to the background: the OS may kill the process
//! at any time after that, and a character's position (and everything else
//! that is not committed by a command transaction) would otherwise be lost
//! since the last disconnect save.

use std::time::Duration;

use anyhow::Result;
use xlqy3_shared::models::PlayerState;

use crate::db;
use crate::session::world_job;
use crate::world::SharedWorld;

pub(crate) use crate::checkpoint_lane::{CheckpointLane, CheckpointReply};

/// The image a checkpoint writes: what a disconnect save would write now
/// (`lifecycle::player_for_disconnect_save`, plus the 离线挂机 start), so a
/// process killed after the checkpoint restores exactly a logout.
fn checkpoint_image(world: &crate::world::World, player: &PlayerState) -> PlayerState {
    let mut persisted = super::lifecycle::player_for_disconnect_save(world, player);
    let now_ms = world.simulation_clock.unix_time_ms();
    crate::afk::offline::begin(
        &mut persisted,
        now_ms,
        crate::inventory::source_local_day_at(now_ms),
    );
    persisted
}

/// Run one checkpoint request inside the session (its character's key is
/// held by the caller, like any session event). The session's revision
/// follows the write, so its next command commits on top of it.
pub(crate) async fn save(
    account: &str,
    revision: &mut i64,
    player: &PlayerState,
    world: &SharedWorld,
    storage_url: &str,
) -> Result<()> {
    let image = world_job::on_world(world, |world| checkpoint_image(world, player)).await;
    let (saved, hold) = {
        let (storage_url, account, expected) =
            (storage_url.to_owned(), account.to_owned(), *revision);
        world_job::storage::request(world, vec![player.name.clone()], move || {
            db::save_player_if_revision(&storage_url, &account, expected, &image)
        })
        .await
    };
    let result = saved.map(|next| *revision = next);
    drop(hold);
    result
}

/// Ask every linked session for a checkpoint save and wait for all of them
/// (at most `limit`). Returns how many sessions saved.
pub(crate) async fn checkpoint_all(world: &SharedWorld, limit: Duration) -> Result<usize> {
    let lanes = world_job::on_world(world, |world| {
        world
            .owners
            .linked
            .iter()
            .map(|(name, session)| (name.clone(), session.checkpoint.clone()))
            .collect::<Vec<_>>()
    })
    .await;
    let mut answers = Vec::new();
    for (name, lane) in lanes {
        if let Some(answer) = lane.request() {
            answers.push((name, answer));
        }
    }
    let mut saved = 0;
    let mut failures = Vec::new();
    let deadline = tokio::time::Instant::now() + limit;
    for (name, answer) in answers {
        match tokio::time::timeout_at(deadline, answer).await {
            Ok(Ok(Ok(()))) => saved += 1,
            // The session left before it answered: its disconnect save
            // writes the same character.
            Ok(Err(_)) => {}
            Ok(Ok(Err(error))) => failures.push(format!("{name}: {error}")),
            Err(_) => failures.push(format!("{name}: no answer in {} ms", limit.as_millis())),
        }
    }
    anyhow::ensure!(
        failures.is_empty(),
        "checkpoint save failed: {}",
        failures.join("; ")
    );
    Ok(saved)
}
