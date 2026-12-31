//! Checkpoint saves: every character in the game is saved now, as its
//! disconnect would save it, and stays connected.
//!
//! The embedded single-player server on Android (`crate::embedded`) asks
//! for one when the app goes to the background: the OS may kill the process
//! at any time after that, and a character's position (and everything else
//! that no command saved) would otherwise be lost since the last disconnect.

use std::time::Duration;

use anyhow::Result;
use xlqy3_shared::models::PlayerState;

use crate::session::world_job;
use crate::world::{SharedWorld, World};

/// The image a checkpoint writes: what a disconnect save would write now
/// (`lifecycle::player_for_disconnect_save`), so a process killed after the checkpoint restores exactly a logout.
fn checkpoint_image(world: &World, player: &PlayerState) -> PlayerState {
    super::lifecycle::player_for_disconnect_save(world, player)
}

/// Hand every character in the game to the saver, each by itself: one that cannot
/// be saved keeps no other from it. The world's revision moves on with each
/// save, and a session takes it at its next turn.
fn save_all_in(world: &mut World) -> usize {
    let owners = &world.owners;
    let names = owners.linked.keys().chain(owners.parked.keys());
    let names = names.cloned().collect::<Vec<_>>();
    let mut saved = 0;
    for name in names {
        let Some(account) = world.process_player_account(&name).map(str::to_owned) else {
            continue;
        };
        let (Some(player), Some(revision)) =
            (world.online.get(&name), world.storage_revisions.get(&name))
        else {
            continue;
        };
        let mut revision = *revision;
        let image = checkpoint_image(world, player);
        let rows = world.rows_to_save(&account, &mut revision, &image);
        world.save_characters(vec![rows]);
        world.storage_revisions.insert(name, revision);
        saved += 1;
    }
    saved
}

/// Save every linked character and wait until storage has them (at most
/// `limit`). Only the caller waits, never the game. Returns how many
/// characters were saved.
pub(crate) async fn checkpoint_all(world: &SharedWorld, limit: Duration) -> Result<usize> {
    let saved = world_job::on_world(world, save_all_in).await;
    tokio::time::timeout(limit, world.saves_written())
        .await
        .map_err(|_| anyhow::anyhow!("the saves took longer than {} ms", limit.as_millis()))??;
    Ok(saved)
}
