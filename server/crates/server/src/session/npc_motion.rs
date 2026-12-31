//! Replay active typed paths only for entities introduced by this projection.
use crate::session::{Out, Outgoing};
use crate::world::{SharedWorld, World};
use anyhow::Result;
use xlqy3_shared::models::S2cMsg;

#[cfg(test)]
pub(crate) async fn plans_for_projection(
    world: &SharedWorld,
    player_map: &str,
    projection: &S2cMsg,
) -> Vec<S2cMsg> {
    crate::session::world_job::on_world(world, |job_world| {
        plans_in(&*job_world, player_map, projection)
    })
    .await
}

/// [`plans_for_projection`] on the world itself (inside a world job).
pub(crate) fn plans_in(world: &World, player_map: &str, projection: &S2cMsg) -> Vec<S2cMsg> {
    let ids: Vec<&str> = match projection {
        S2cMsg::EnterMap { map_id, npcs, .. } | S2cMsg::NpcVisibility { map_id, npcs, .. }
            if map_id == player_map =>
        {
            npcs.iter().map(|npc| npc.id.as_str()).collect()
        }
        S2cMsg::NpcSpawned { npc } => vec![npc.id.as_str()],
        _ => return Vec::new(),
    };
    let Some(map) = world.maps.get(player_map) else {
        return Vec::new();
    };
    ids.into_iter()
        .filter_map(|id| map.npc_motion_plan(id))
        .collect()
}

pub(crate) async fn write_projection(
    world: &SharedWorld,
    player_map: &str,
    writer: &mut Out,
    projection: S2cMsg,
) -> Result<()> {
    crate::session::world_job::on_world(world, |job_world| {
        write_projection_in(&mut *job_world, player_map, writer, projection)
    })
    .await
}

/// [`write_projection`] on the world itself (inside a world job).
pub(crate) fn write_projection_in(
    world: &mut crate::world::World,
    player_map: &str,
    writer: &mut Out,
    projection: S2cMsg,
) -> Result<()> {
    let plans = plans_in(world, player_map, &projection);
    writer.push(Outgoing::Message(projection));
    for plan in plans {
        writer.push(Outgoing::Message(plan));
    }
    Ok(())
}
