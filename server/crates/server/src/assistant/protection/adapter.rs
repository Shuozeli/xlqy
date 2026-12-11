use super::Observation;
use crate::{
    assistant::{escape, meditation, Phase},
    world::{SessionVisibility, World},
};
use xlqy3_shared::models::{NpcInstance, PlayerState};

pub(crate) fn observe(player: &PlayerState, world: &World) -> Observation {
    let npcs = world
        .maps
        .get(&player.location.map)
        .map(|map| map.npcs.as_slice())
        .unwrap_or_default();
    observe_npcs(player, world, npcs)
}

pub(crate) fn observe_visible(
    player: &PlayerState,
    world: &World,
    visibility: &SessionVisibility,
) -> Observation {
    let npcs: Vec<_> = world
        .maps
        .get(&player.location.map)
        .into_iter()
        .flat_map(|map| map.npcs.iter())
        .filter(|npc| visibility.source_npc_visible(&player.location.map, &npc.id))
        .cloned()
        .collect();
    observe_npcs(player, world, &npcs)
}

fn observe_npcs(player: &PlayerState, world: &World, npcs: &[NpcInstance]) -> Observation {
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
            npcs,
            running,
            already_escaping,
        ),
        escape: escape::observe(player, npcs, running),
    }
}
