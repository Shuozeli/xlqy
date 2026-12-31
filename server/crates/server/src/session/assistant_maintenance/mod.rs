use crate::session::Out;
use crate::world::{SessionVisibility, SharedWorld};
use anyhow::Result;
use xlqy3_shared::models::{C2sMsg, ItemContainer, ItemService, PlayerState};

pub(super) async fn execute(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    writer: &mut Out,
    map_rx: &mut Option<crate::world::MapSubscription>,
    visibility: &mut SessionVisibility,
    callback_counter: u64,
) -> Result<()> {
    if crate::social::is_feud_locked(player)
        || !crate::assistant::maintenance::repair_due(
            &player.assistant_profile.config,
            callback_counter,
            player.dead,
        )
    {
        return Ok(());
    }
    let mut response = super::handle_assistant_command(
        C2sMsg::ItemService {
            service: ItemService::Repair,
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
    crate::session::outgoing::push_batch(writer, &mut response);
    Ok(())
}

#[cfg(test)]
mod tests;
