//! A walk of the assistant that has no effect leaves a line in the log.
use crate::world::World;
use xlqy3_shared::models::PlayerState;

/// At most one line a minute for each character and reason
/// (`Runtime::ignored_walk`); `times` counts the walks since the last one.
pub(super) fn note(
    player: &PlayerState,
    world: &mut World,
    navigation_id: u64,
    reason: &'static str,
    now_ms: u64,
) {
    let Some(times) = world
        .assistant_runtimes
        .get_mut(&player.name)
        .and_then(|runtime| runtime.ignored_walk(reason, now_ms))
    else {
        return;
    };
    tracing::info!(
        player = %player.name,
        map = %player.map,
        x = player.x,
        y = player.y,
        state = ?player.entity_state,
        moving = player.move_running,
        navigation_id,
        reason,
        times,
        "assistant walk not carried out"
    );
}
