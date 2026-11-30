use crate::{
    assistant::auto_open::Selection,
    world::{SessionVisibility, SharedWorld},
};
use anyhow::Result;
use tokio::io::AsyncWriteExt;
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
    let Some(command) = selection.command(&player.inventory) else {
        return Ok(());
    };
    let response = super::handle_assistant_command(
        command,
        account,
        revision,
        player,
        world,
        storage_url,
        map_rx,
        visibility,
    )
    .await?;
    writer.write_all(&response).await?;
    if let Some(runtime) = world.lock().await.assistant_runtimes.get_mut(&player.name) {
        // Source AddUseItemStat follows the void UseItem call, so a
        // server-side rejection is still an attempted use.
        runtime.record_item_use_attempt(&selection.item_name);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
