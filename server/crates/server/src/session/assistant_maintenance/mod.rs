use crate::world::{SessionVisibility, SharedWorld};
use anyhow::Result;
use tokio::io::AsyncWriteExt;
use xlqy3_shared::models::{C2sMsg, ItemContainer, PlayerState, S2cMsg};

pub(super) async fn execute(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    writer: &mut (impl tokio::io::AsyncWrite + Unpin),
    map_rx: &mut Option<tokio::sync::broadcast::Receiver<S2cMsg>>,
    visibility: &mut SessionVisibility,
    callback_counter: u64,
) -> Result<()> {
    let services = crate::assistant::maintenance::services(
        &player.assistant_profile.config,
        callback_counter,
        player.dead,
    );
    for service in services {
        let response = super::handle_assistant_command(
            C2sMsg::ItemService {
                service,
                container: ItemContainer::Bag,
                slot: 0,
                all_items: true,
                shop_id: String::new(),
                npc_id: String::new(),
            },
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
    }
    Ok(())
}

#[cfg(test)]
mod tests;
