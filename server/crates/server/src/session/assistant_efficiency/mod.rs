use crate::{
    assistant::item_use::Selection,
    world::{SessionVisibility, SharedWorld},
};
use anyhow::Result;
use xlqy3_shared::models::{PlayerState, S2cMsg};

pub(super) async fn execute(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    writer: &mut (impl tokio::io::AsyncWrite + Unpin),
    map_rx: &mut Option<tokio::sync::broadcast::Receiver<S2cMsg>>,
    visibility: &mut SessionVisibility,
    now_ms: u64,
    run_id: u64,
    runtime_revision: u64,
    selection: Selection,
) -> Result<()> {
    let current = world
        .lock()
        .await
        .assistant_runtimes
        .get(&player.name)
        .is_some_and(|runtime| {
            runtime.run_id == run_id
                && runtime.revision == runtime_revision
                && runtime.phase != crate::assistant::Phase::Idle
        });
    if !current {
        return Ok(());
    }
    // Random teleport charms follow the same source AutoUseItem preparation as
    // medicine charms: stand, dismount, enter the six-callback wait, then use
    // the exact selected source instance through ordinary item authority.
    super::assistant_medicine::execute_item_use(
        selection,
        account,
        revision,
        player,
        world,
        storage_url,
        writer,
        map_rx,
        visibility,
        now_ms,
    )
    .await
}

#[cfg(test)]
mod tests;
