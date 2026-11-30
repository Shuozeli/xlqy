use crate::{
    assistant::medicine::ItemUse,
    movement,
    session::assistant_motion,
    world::{SessionVisibility, SharedWorld},
};
use anyhow::Result;
use tokio::io::AsyncWriteExt;
use xlqy3_shared::{
    codec::write_frame,
    encode::encode_s2c,
    models::{MotionStopReason, PlayerState, S2cMsg},
};

pub(in crate::session) async fn execute(
    request: ItemUse,
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    writer: &mut (impl tokio::io::AsyncWrite + Unpin),
    map_rx: &mut Option<tokio::sync::broadcast::Receiver<S2cMsg>>,
    visibility: &mut SessionVisibility,
    now_ms: u64,
) -> Result<()> {
    if request.command(&player.inventory).is_none() {
        return Ok(());
    }
    if request.item_name.contains('符') {
        let stopped = {
            let mut world = world.lock().await;
            world
                .assistant_runtimes
                .entry(player.name.clone())
                .or_default()
                .begin_charm_use();
            world
                .assistant_navigations
                .remove(&player.name)
                .map(|navigation| {
                    movement::retain_stopped_route_checkpoint(
                        player,
                        &navigation.map_id,
                        navigation.last_accepted_checkpoint,
                    );
                    assistant_motion::publish_stopped_route(
                        player,
                        &world,
                        &navigation,
                        now_ms,
                        MotionStopReason::Replanned,
                    )
                })
        };
        if let Some(stopped) = stopped {
            write_frame(writer, &encode_s2c(&stopped)).await?;
        }
    }
    // Do not let an earlier selected slot address a replacement item after
    // preparatory commands. DB admission assigns stable nonzero identities.
    let mut port = super::port::SessionPort {
        account,
        revision,
        player,
        world,
        storage_url,
        map_rx,
        visibility,
        response: Vec::new(),
    };
    let attempted = super::use_item::execute(&mut port, &request).await?;
    writer.write_all(&port.response).await?;
    if attempted {
        if let Some(runtime) = world
            .lock()
            .await
            .assistant_runtimes
            .get_mut(&port.player.name)
        {
            runtime.record_item_use_attempt(&request.item_name);
        }
    }
    Ok(())
}
