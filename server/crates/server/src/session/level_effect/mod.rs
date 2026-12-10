//! Player level-up presentation.
//!
//! The Windows client's `KmGame::RecvSpcLevel` (GameClient/Src/GameMain.cpp
//! 1415-1421) answers NM_SPC_LEVEL with
//! `m_Spc.SendEffect("\\Skill\\效果\\升级\\%03d.txt", GmRandom(1, 5))`:
//! `KmNpc::SendEffect` (blade2/src/KmNpc.cpp 2248-2257) plays the effect on
//! the local character and sends NM_SPC_EFFECT, which the server's
//! `RecvSpcEffect` (GameServer/Src/GameMain.cpp 2492-2502) rebroadcasts to
//! the rest of the map. The web protocol is server authoritative, so the
//! server selects the variant once and publishes the same typed
//! `S2cSkillPresentation(ActorEffect)` to the actor privately (the map
//! filter drops a viewer's own presentations) and to nearby map subscribers.

use rand::Rng;
use xlqy3_shared::models::{PlayerState, S2cMsg};

use crate::task_ir::TaskActorEffectPresentation;

/// Source `GmRandom(1, 5)` range of `效果/升级/%03d`.
pub(crate) const LEVEL_EFFECT_VARIANTS: std::ops::RangeInclusive<u8> = 1..=5;

/// One deterministic level-up effect for `player` at its current level.
pub(crate) fn player_level_effect(
    player: &PlayerState,
    variant: u8,
) -> TaskActorEffectPresentation {
    TaskActorEffectPresentation {
        cast_id: format!(
            "level-up/{}/{}/{variant}",
            player.name, player.progress.level
        ),
        actor_name: player.name.clone(),
        skill_id: xlqy3_shared::tr!(fmt "效果/升级/{variant:03}"),
        map_id: player.location.map.clone(),
        x: player.location.x,
        y: player.location.y,
        direction: player.location.move_direction,
    }
}

/// Source `AddSpcFightExp` level-up tail (GameServer/Src/GameMain.cpp
/// 6768-6775), shared by every EXP source: kill, team/partner/apprentice
/// share, rebound kill, task `AddExp`, items, auto-EXP and global EXP.
pub(crate) fn level_up_notice(player: &PlayerState) -> String {
    xlqy3_shared::tr!("恭喜『{}』升到了{}级", player.name, player.progress.level).into()
}

/// Fan one level-up effect out to the actor's map and return the actor's
/// private copy. Call after the level change has committed and while the
/// world lock is not held.
///
/// This is the one level-up helper: it also refreshes the team member level
/// (`m_Team->AddMember`) and sends 「恭喜『X』升到了N级」 with
/// `SendMsgToNear`, so no level-up path can miss either.
#[cfg(test)]
pub(crate) async fn publish_player_level_effect(
    player: &PlayerState,
    world: &crate::world::SharedWorld,
) -> S2cMsg {
    crate::session::world_job::on_world(world, |job_world| {
        publish_player_level_effect_in(player, &mut *job_world)
    })
    .await
}

/// [`publish_player_level_effect`] on the world itself (inside a world job).
pub(crate) fn publish_player_level_effect_in(
    player: &PlayerState,
    world: &mut crate::world::World,
) -> S2cMsg {
    let variant = rand::thread_rng().gen_range(LEVEL_EFFECT_VARIANTS);
    let message = player_level_effect(player, variant).message();
    if let Some(map) = world.maps.get(&player.location.map) {
        map.broadcast(message.clone());
    }
    if let Some(team_update) = world.sync_party_player_projection(player) {
        crate::session::publish_private_team_message(&world, "", &team_update);
    }
    world.send_system_near(
        &player.location.map,
        player.location.x,
        player.location.y,
        &level_up_notice(player),
    );
    message
}

#[cfg(test)]
mod tests;
