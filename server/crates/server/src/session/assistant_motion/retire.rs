use crate::{assistant, movement, session::assistant_cast::SessionPort, world::World};
use xlqy3_shared::{
    codec::write_frame,
    encode::encode_s2c,
    models::{MotionStopReason, PlayerState, S2cMsg},
};

/// Apply a correlated reducer cancellation before its next intent is executed.
pub(in crate::session) fn cancel_navigation(
    player: &mut PlayerState,
    world: &mut World,
    navigation_id: u64,
    now_ms: u64,
) -> Option<S2cMsg> {
    if !world
        .assistant_navigations
        .get(&player.name)
        .is_some_and(|execution| execution.navigation_id == navigation_id)
    {
        return None;
    }
    let execution = world.assistant_navigations.remove(&player.name)?;
    movement::retain_stopped_route_checkpoint(
        player,
        &execution.map_id,
        execution.last_accepted_checkpoint,
    );
    Some(publish_stopped_route(
        player,
        world,
        &execution,
        now_ms,
        MotionStopReason::Replanned,
    ))
}

/// A typed plan reaches the same map observers and same-map teammates as its
/// original plan. The caller separately decides whether source Pos authority
/// is carried (ordinary retirement) or has rolled back (rejected checkpoint).
pub(in crate::session) fn publish_stopped_route(
    player: &PlayerState,
    world: &World,
    execution: &assistant::NavigationExecution,
    now_ms: u64,
    reason: MotionStopReason,
) -> S2cMsg {
    let stopped = assistant::motion_stopped(execution, player, now_ms, reason);
    if execution.map_id == player.map {
        if let Some(map) = world.maps.get(&player.map) {
            map.broadcast(stopped.clone());
        }
        world.publish_same_map_team_event(player, &stopped);
    }
    stopped
}

/// Call only after confirmed Stand/Sit. Retire this run's schedule without
/// touching another run or reporting a navigation failure for a deliberate stop.
pub(in crate::session) async fn retire(
    port: &mut SessionPort<'_>,
    run_id: u64,
    revision: u64,
    now_ms: u64,
) -> anyhow::Result<()> {
    let stopped = {
        let mut world = port.world.lock().await;
        let matches = world
            .assistant_navigations
            .get(&port.player.name)
            .is_some_and(|nav| nav.run_id == run_id && nav.runtime_revision == revision);
        if matches {
            let nav = world
                .assistant_navigations
                .remove(&port.player.name)
                .unwrap();
            if let Some(runtime) = world.assistant_runtimes.get_mut(&port.player.name) {
                runtime.navigation_stopped(nav.navigation_id);
            }
            movement::retain_stopped_route_checkpoint(
                port.player,
                &nav.map_id,
                nav.last_accepted_checkpoint,
            );
            Some(publish_stopped_route(
                port.player,
                &world,
                &nav,
                now_ms,
                MotionStopReason::Replanned,
            ))
        } else {
            None
        }
    };
    if let Some(stopped) = stopped {
        write_frame(&mut port.response, &encode_s2c(&stopped)).await?;
    }
    Ok(())
}
