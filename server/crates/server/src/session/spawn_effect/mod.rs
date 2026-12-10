//! Login spawn presentation.
//!
//! After `SendSpcEnterMap`, the source server's login sends
//! `SendSpcEffect(Spc, "\\Skill\\效果\\出生\\%03d.txt", GmRandom(1, 4))`
//! (GameServer/Src/GameMain.cpp 6957-6960): one NM_SPC_EFFECT naming the
//! player, sent with `SendMapMsg` to everyone near the player's position,
//! the player included (GameMain.cpp 8620-8628). The web server selects the
//! variant once and publishes the same typed `S2cSkillPresentation`
//! (ActorEffect) to nearby map subscribers and privately to the admitted
//! connection, because the map filter drops a viewer's own presentations.

use rand::Rng;
use xlqy3_shared::models::{PlayerState, S2cMsg};

use crate::task_ir::TaskActorEffectPresentation;
use crate::world::SharedWorld;

/// Source `GmRandom(1, 4)` range of `效果/出生/%03d`.
pub(crate) const SPAWN_EFFECT_VARIANTS: std::ops::RangeInclusive<u8> = 1..=4;

/// One deterministic login spawn effect for `player` at its admitted point.
pub(crate) fn player_spawn_effect(
    player: &PlayerState,
    variant: u8,
) -> TaskActorEffectPresentation {
    TaskActorEffectPresentation {
        cast_id: format!("login-spawn/{}/{variant}", player.name),
        actor_name: player.name.clone(),
        skill_id: xlqy3_shared::tr!(fmt "效果/出生/{variant:03}"),
        map_id: player.location.map.clone(),
        x: player.location.x,
        y: player.location.y,
        direction: player.location.move_direction,
    }
}

/// Fan the login spawn effect out to the player's map and return the
/// admitted connection's private copy. Call while the world lock is free.
pub(crate) async fn publish_login_spawn_effect(
    player: &PlayerState,
    world: &SharedWorld,
) -> S2cMsg {
    crate::session::world_job::on_world(world, |job_world| {
        publish_login_spawn_effect_in(player, &mut *job_world)
    })
    .await
}

/// [`publish_login_spawn_effect`] on the world itself (inside a world job).
pub(crate) fn publish_login_spawn_effect_in(
    player: &PlayerState,
    world: &mut crate::world::World,
) -> S2cMsg {
    let variant = rand::thread_rng().gen_range(SPAWN_EFFECT_VARIANTS);
    let message = player_spawn_effect(player, variant).message();
    if let Some(map) = world.maps.get(&player.location.map) {
        map.broadcast(message.clone());
    }
    message
}

#[cfg(test)]
mod tests;
