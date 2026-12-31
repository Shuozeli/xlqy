//! Guild capability expiry against the server clock.

use std::sync::atomic::Ordering;

use crate::runtime::inbox::{FBS_WORLD, FBS_WORLD_REVISION};

/// Expire the world's guild capabilities at `server_now_ms` (none while
/// the server clock is not anchored yet).
pub(crate) fn expire_guild_capabilities_at(server_now_ms: Option<u64>) {
    let Some(server_now_ms) = server_now_ms else {
        return;
    };
    let changed = FBS_WORLD
        .lock()
        .unwrap()
        .as_mut()
        .is_some_and(|world| world.guild.expire_capabilities_at(server_now_ms));
    if changed {
        FBS_WORLD_REVISION.fetch_add(1, Ordering::Relaxed);
    }
}
