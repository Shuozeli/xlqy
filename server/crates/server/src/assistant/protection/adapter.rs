use super::Observation;
use crate::{
    assistant::{escape, meditation, Phase},
    world::World,
};
use xlqy3_shared::models::{NpcInstance, PlayerState};

/// `npcs` are the actors this player's assistant sees.
pub(crate) fn observe(
    player: &PlayerState,
    world: &World,
    npcs: &[&NpcInstance],
) -> Observation {
    let running = world
        .assistant_runtimes
        .get(&player.name)
        .is_some_and(|runtime| runtime.phase != Phase::Idle);
    let already_escaping = world
        .assistant_runtimes
        .get(&player.name)
        .is_some_and(|runtime| matches!(runtime.protection_state, super::State::Escaping { .. }));
    Observation {
        meditation_config: player.assistant_profile.config.meditation.clone(),
        escape_config: player.assistant_profile.config.escape.clone(),
        meditation: meditation::observe(
            player,
            &world.data.items,
            &world.data.skills,
            npcs.iter().copied(),
            running,
            already_escaping,
        ),
        escape: escape::observe(player, npcs.iter().copied(), running),
    }
}
