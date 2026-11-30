//! Replay active typed paths only for entities introduced by this projection.
use crate::world::SharedWorld;
use anyhow::Result;
use xlqy3_shared::models::S2cMsg;

pub(crate) async fn plans_for_projection(
    world: &SharedWorld,
    player_map: &str,
    projection: &S2cMsg,
) -> Vec<S2cMsg> {
    let ids: Vec<&str> = match projection {
        S2cMsg::EnterMap { map_id, npcs, .. } | S2cMsg::NpcVisibility { map_id, npcs, .. }
            if map_id == player_map =>
        {
            npcs.iter().map(|npc| npc.id.as_str()).collect()
        }
        S2cMsg::NpcSpawned { npc } => vec![npc.id.as_str()],
        _ => return Vec::new(),
    };
    let world = world.lock().await;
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
    writer: &mut (impl tokio::io::AsyncWrite + Unpin),
    projection: S2cMsg,
) -> Result<()> {
    let plans = plans_for_projection(world, player_map, &projection).await;
    super::write_s2c_messages(writer, &[projection]).await?;
    super::write_s2c_messages(writer, &plans).await
}
