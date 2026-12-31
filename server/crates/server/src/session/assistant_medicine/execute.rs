use crate::session::{Out, Outgoing};
use crate::{
    assistant::medicine::ItemUse,
    movement,
    session::assistant_motion,
    world::{SessionVisibility, SharedWorld},
};
use anyhow::Result;
use xlqy3_shared::models::{MotionStopReason, PlayerState};

pub(in crate::session) async fn execute(
    request: ItemUse,
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    writer: &mut Out,
    map_rx: &mut Option<crate::world::MapSubscription>,
    visibility: &mut SessionVisibility,
    now_ms: u64,
) -> Result<()> {
    if request.command(&player.inventory).is_none() {
        return Ok(());
    }
    if crate::travel_scrolls::wants_a_stop(&request.item_name) {
        let stopped = {
            // A world job (stage 3a, `session::world_job`).
            let job_result =
                crate::session::world_job::run(world, player, |job_world, job_player| {
                    crate::session::world_job::with_player(
                        job_world,
                        job_player,
                        |job_world, player| {
                            let world = &mut *job_world;
                            let runtime = world
                                .assistant_runtimes
                                .entry(player.name.clone())
                                .or_default();
                            if request.item_name.contains('符') {
                                runtime.begin_charm_use();
                            } else {
                                runtime.begin_scroll_use();
                            }
                            {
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
                            }
                        },
                    )
                })
                .await;
            job_result
        };
        if let Some(stopped) = stopped {
            writer.push(Outgoing::Message(stopped));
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
        response: Out::new(),
    };
    let attempted = super::use_item::execute(&mut port, &request).await?;
    crate::session::outgoing::push_batch(writer, &mut port.response);
    if attempted {
        if let Some(runtime) = world
            .lease()
            .await
            .assistant_runtimes
            .get_mut(&port.player.name)
        {
            runtime.record_item_use_attempt(&request.item_name);
        }
    }
    Ok(())
}
