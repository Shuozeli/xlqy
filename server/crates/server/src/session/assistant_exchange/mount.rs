//! Source `TAutoForm::AutoMove` mount handling for the exchange walk
//! (GameClient/Src/Assistant.cpp:963-974, 1340-1365): `AutoMount` before
//! `DoRun`, and `GetDownMount` when the run did not start.

use crate::session::assistant_meditation::{execute, Port, PoseRequest};
use anyhow::Result;
use xlqy3_shared::models::{C2sMsg, EntityState};

/// Source `AutoMount`: with 自动坐骑 on and a mount equipped but not ridden,
/// stand and mount. A rejected mount does not stop the walk.
pub(super) async fn auto_mount(port: &mut impl Port) -> Result<()> {
    let player = port.player();
    if player.actor.dead
        || player.is_mounted()
        || !player.assistant_profile.config.auto_mount
        || player.derived.mount_id == 0
        || !player.has_mount_equipped()
    {
        return Ok(());
    }
    if player.actor.entity_state != EntityState::Stand {
        execute(port, PoseRequest::Stand).await?;
    }
    if port.player().actor.dead {
        return Ok(());
    }
    port.execute(C2sMsg::SetMount { mounted: true }).await
}

/// Source `GetDownMount`: stand, then dismount if riding.
pub(super) async fn get_down_mount(port: &mut impl Port) -> Result<()> {
    execute(port, PoseRequest::Stand).await?;
    execute(port, PoseRequest::Dismount).await?;
    Ok(())
}

#[cfg(test)]
#[path = "mount_tests.rs"]
mod tests;
