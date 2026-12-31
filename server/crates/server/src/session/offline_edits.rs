//! A login must not bring back a save that was changed after it was read.

use anyhow::{Context, Result};
use xlqy3_shared::models::PlayerState;

use super::load_player_record_blocking;
use crate::world::SharedWorld;

/// Bring `player`, read for a login, up to date with what the admin tool
/// changed in storage since ([`crate::world::World::note_offline_edit`]).
/// Nothing may wait between this and the character's entry into the world:
/// from then on the tool changes the character there.
pub(super) async fn catch_up(
    world: &SharedWorld,
    storage_url: &str,
    account: &str,
    player: &mut PlayerState,
    revision: &mut i64,
) -> Result<()> {
    let mut read_after = None;
    loop {
        let edit = {
            let world = world.open();
            let online = world.online.contains_key(&player.name);
            world
                .offline_edits
                .get(&player.name)
                .filter(|_| !online)
                .copied()
        };
        let Some(edit) = edit.filter(|edit| edit.revision > *revision) else {
            return Ok(());
        };
        if read_after == Some(edit) {
            // Read after the change, which did not take place then.
            return Ok(());
        }
        let loaded = load_player_record_blocking(world, storage_url, account, &player.name)
            .await?
            .context(xlqy3_shared::tr!("角色数据读取失败，请稍后再试"))?;
        (*player, *revision) = (loaded.player, loaded.revision);
        world.open().v3.forget_player(&player.name);
        super::v3::load_record(world, storage_url, account, &player.name).await?;
        read_after = Some(edit);
    }
}
