//! Bind existing owned actors only. Normal companion AI still owns movement/hits.
use crate::{
    assistant::{CompanionRelease, CompanionTarget},
    world::World,
};
use xlqy3_shared::models::{EntityInteraction, EntityKind, PlayerState};

pub(super) fn apply(world: &mut World, player: &PlayerState, token: &CompanionTarget) -> usize {
    if player.actor.dead
        || player.pools.life <= 0
        || player.location.map != token.map_id
        || !world
            .assistant_runtimes
            .get(&player.name)
            .is_some_and(|runtime| runtime.accepts_companion_target(token))
    {
        return 0;
    }
    let Some(map) = world.maps.get_mut(&player.location.map) else {
        return 0;
    };
    if !map.npcs.iter().any(|npc| {
        npc.id == token.target_entity_id
            && npc.entity_kind == EntityKind::Enemy
            && npc.is_alive()
            && matches!(
                npc.interaction,
                EntityInteraction::PassiveAttack | EntityInteraction::ActiveAttack
            )
    }) {
        return 0;
    }
    let mut changed = 0;
    for npc in &mut map.npcs {
        if npc.owner_name == player.name
            && npc.is_alive()
            && matches!(npc.entity_kind, EntityKind::Pet | EntityKind::Summon)
            && npc.owned_target_id != token.target_entity_id
        {
            npc.owned_target_id.clone_from(&token.target_entity_id);
            changed += 1;
        }
    }
    changed
}

pub(super) fn release(world: &mut World, player: &PlayerState, token: &CompanionRelease) -> usize {
    if player.location.map != token.map_id
        || !world
            .assistant_runtimes
            .get(&player.name)
            .is_some_and(|runtime| runtime.accepts_companion_release(token))
    {
        return 0;
    }
    let Some(map) = world.maps.get_mut(&player.location.map) else {
        return 0;
    };
    let mut changed = 0;
    for npc in &mut map.npcs {
        if npc.owner_name == player.name
            && matches!(npc.entity_kind, EntityKind::Pet | EntityKind::Summon)
            && npc.owned_target_id == token.target_entity_id
        {
            npc.owned_target_id.clear();
            changed += 1;
        }
    }
    changed
}

#[cfg(test)]
mod tests;
