mod entity;
mod ignored;
mod interrupt;
mod manual_control;
mod ownership;
mod reaffirm;
mod retire;
mod roaming;
mod source_run;

pub(super) use entity::chase;
pub(super) use interrupt::interrupt;
pub(super) use manual_control::{
    accept_client_checkpoint, defer_client_run, owned_checkpoint_origin, retire_client_stand,
};
pub(super) use reaffirm::publish_legacy_player_run;
pub(super) use reaffirm::{eligible as source_run_eligible, existing_run as reaffirm_existing_run};
pub(super) use retire::{cancel_navigation, publish_stopped_route, retire};
pub(super) use roaming::roam;

use super::assistant_cast::SessionPort;
use crate::assistant::walks::{PlannedWalk, WalkFor};
use crate::passability::{SourcePath, CELL_HEIGHT, CELL_WIDTH};
use crate::world::World;

/// Step two of a walk of the 仙侣助手: its route is planned, or could not be.
pub(super) async fn set_out(
    port: &mut SessionPort<'_>,
    planned: PlannedWalk,
    now_ms: u64,
) -> anyhow::Result<()> {
    match planned.walk.clone() {
        WalkFor::Intent(intent @ crate::assistant::Intent::NavigateToEntity { .. }) => {
            entity::set_out(port, &intent, planned, now_ms).await
        }
        WalkFor::Intent(intent) => roaming::set_out(port, &intent, planned, now_ms).await,
        WalkFor::Exchange { run_id, revision } => {
            super::assistant_exchange::set_out(port, (run_id, revision), planned, now_ms).await
        }
    }
}

pub(super) fn next_movement_id(world: &mut World) -> u64 {
    world.next_assistant_movement_id = world.next_assistant_movement_id.saturating_add(1).max(1);
    world.next_assistant_movement_id
}

/// Whether the hero still is where the route begins, and has not been sent
/// somewhere else in the meantime.
pub(super) fn starts_here(port: &SessionPort<'_>, planned: &PlannedWalk) -> bool {
    let cell = |(x, y): (u16, u16)| (x / CELL_WIDTH, y / CELL_HEIGHT);
    let player = &port.player;
    planned.question.map == player.map
        && cell(planned.question.from) == cell((player.x, player.y))
        && planned.question.over_low == player.is_mounted()
        && (planned.was_running || !player.move_running)
}

/// The planned route (`Some(None)`: there is no way). `None` when there is no
/// answer, or the hero is elsewhere by now: the walk is called off, and the
/// assistant's next callback asks again.
async fn usable_route(
    port: &SessionPort<'_>,
    planned: &PlannedWalk,
    navigation_id: u64,
    now_ms: u64,
) -> Option<Option<SourcePath>> {
    if let (Ok(path), true) = (&planned.answer, starts_here(port, planned)) {
        return Some(path.clone());
    }
    let reason = if planned.answer.is_err() {
        "route-not-planned"
    } else {
        "route-from-elsewhere"
    };
    let mut world = port.world.lease().await;
    ignored::note(port.player, &mut world, navigation_id, reason, now_ms);
    if let Some(runtime) = world.assistant_runtimes.get_mut(&port.player.name) {
        runtime.navigation_stopped(navigation_id);
    }
    None
}

#[cfg(test)]
mod cancelled_walk_tests;
#[cfg(test)]
mod dorun_continuation_tests;
#[cfg(test)]
mod live_speed_roam_tests;
#[cfg(test)]
mod planned_walk_tests;
#[cfg(test)]
mod reaffirm_tests;
#[cfg(test)]
mod tests;
