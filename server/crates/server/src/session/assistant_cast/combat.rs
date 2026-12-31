use super::{preparation::Port, prepare};
use crate::{
    assistant::{self, CombatPreparation, Intent},
    world::SharedWorld,
};
use anyhow::Result;

/// Execute normal preparation commands only for the current lease, then
/// re-observe authoritative state before continuing the same attack decision.
pub(in crate::session) async fn prepare_combat(
    port: &mut impl Port,
    world: &SharedWorld,
    token: &CombatPreparation,
) -> Result<Vec<Intent>> {
    let current = world
        .lease()
        .await
        .assistant_runtimes
        .get(&port.player().name)
        .is_some_and(|runtime| runtime.accepts_combat_preparation(token));
    if !current {
        return Ok(Vec::new());
    }
    // On a map change, skip commands but let the reducer release the old lease.
    let ready = port.player().map == token.map_id && prepare(port).await?;
    let player = port.player();
    let mut world = world.lease().await;
    let observation = assistant::observe_world(player, &world, port.visibility());
    Ok(world
        .assistant_runtimes
        .get_mut(&player.name)
        .map(|runtime| {
            runtime.combat_prepared(
                token,
                ready,
                &observation.player,
                &observation.targets,
                &observation.skills,
            )
        })
        .unwrap_or_default())
}
