use crate::world::{SessionVisibility, World};
use xlqy3_shared::models::{NpcInstance, PlayerState};

/// The actors that the player's connection has, in the order of their map.
pub(in crate::assistant) fn sent<'a>(
    player: &PlayerState,
    world: &'a World,
    visibility: Option<&SessionVisibility>,
) -> Vec<&'a NpcInstance> {
    let Some(map) = world.maps.get(&player.map) else {
        return Vec::new();
    };
    match visibility {
        Some(visible) => map.npcs_with_ids(visible.source_npc_ids(&player.map)),
        None => map.npcs.iter().collect(),
    }
}

/// Whether the player's assistant sees this one there.
pub(in crate::assistant) fn sees<'a>(
    player: &'a PlayerState,
    world: &'a World,
) -> impl Fn(&str, u16, u16) -> bool + 'a {
    let sight = world.assistant_sight;
    let runtime = world.assistant_runtimes.get(&player.name);
    move |id, x, y| {
        sight.sees(player, x, y)
            || sight.holds(player, x, y) && runtime.is_some_and(|runtime| runtime.is_after(id))
    }
}
