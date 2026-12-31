use crate::session::Out;
use crate::{
    assistant::auto_open::Selection,
    world::{SessionVisibility, SharedWorld},
};
use anyhow::Result;
use xlqy3_shared::models::{C2sMsg, PlayerState};

pub(super) async fn execute(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    writer: &mut Out,
    map_rx: &mut Option<crate::world::MapSubscription>,
    visibility: &mut SessionVisibility,
    run_id: u64,
    runtime_revision: u64,
    selection: Selection,
) -> Result<()> {
    let current = world
        .lease()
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
    // Nobody can use an item on a mount, a flying bird (`item-use-mounted`).
    let dismount = player
        .is_mounted()
        .then_some(C2sMsg::SetMount { mounted: false });
    let Some(open) = selection.command(&player.inventory) else {
        return Ok(());
    };
    let packages = |player: &PlayerState| {
        let inventory = &player.inventory;
        let slots = inventory.bag.iter().chain(&inventory.quick).flatten();
        let same = slots.filter(|item| item.name == selection.item_name);
        same.map(|item| u32::from(item.quantity)).sum::<u32>()
    };
    let before = packages(player);
    for command in dismount.into_iter().chain([open]) {
        let mut response = super::handle_assistant_command(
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
        crate::session::outgoing::push_batch(writer, &mut response);
    }
    let stayed_closed = packages(player) >= before;
    let mut world = world.lease().await;
    let now_ms = world.simulation_clock.unix_time_ms();
    if let Some(runtime) = world.assistant_runtimes.get_mut(&player.name) {
        // Source AddUseItemStat follows the void UseItem call, so a
        // server-side rejection is still an attempted use.
        runtime.record_item_use_attempt(&selection.item_name);
        if stayed_closed {
            runtime.package_stayed_closed(now_ms);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
