//! Commands as world jobs (stage 3a, docs/design/engine-framework.md).
//!
//! The world is moving to one owner (`engine_host::Owner`) that runs every
//! command as a synchronous job on `&mut World`, with `World::online` as the
//! only copy of each player. Until every writer is such a job, a session
//! still keeps its own copy of its player, so a migrated command runs
//! through [`run`]: under one world lock the session's copy is written into
//! the world, the job runs on the world's copy, and the session takes the
//! result back. A job never awaits, so it can move to the world owner
//! unchanged; once nothing writes the session's copy any more, the copying
//! goes away.

use std::time::Instant;

use xlqy3_shared::models::{PlayerState, S2cMsg};

use crate::world::{SharedWorld, World};

/// Run `job` for `player` on the world (see the module docs). `job` gets the
/// world and the player's name; the player is `world.online[name]`.
pub(crate) async fn run<R>(
    world: &SharedWorld,
    player: &mut PlayerState,
    job: impl FnOnce(&mut World, &str) -> R,
) -> R {
    run_in(&mut *world.lock().await, player, job)
}

/// [`run`] inside a job that already has the world: a command that became a
/// job keeps the jobs it already contained.
pub(crate) fn run_in<R>(
    world: &mut World,
    player: &mut PlayerState,
    job: impl FnOnce(&mut World, &str) -> R,
) -> R {
    let name = player.name.clone();
    let was_online = world.online.contains_key(&name);
    world.online.insert(name.clone(), player.clone());
    let result = job(world, &name);
    if let Some(updated) = world.online.get(&name) {
        *player = updated.clone();
    }
    if !was_online {
        world.online.remove(&name);
    }
    result
}

/// Run `body` with the world and a working copy of `name`'s player, written
/// back to `world.online` when it ends: the shape a handler had with the
/// world locked and the session's copy at hand, so a single-lock handler
/// body moves into a job unchanged. Call it inside [`run`], which puts the
/// player online.
pub(crate) fn with_player<R>(
    world: &mut World,
    name: &str,
    body: impl FnOnce(&mut World, &mut PlayerState) -> R,
) -> R {
    let mut player = world
        .online
        .get(name)
        .cloned()
        .expect("world_job::run puts the player online");
    let result = body(world, &mut player);
    world.online.insert(name.to_owned(), player);
    result
}

/// `SetPkMode` (`RecvSpcPk`): switch the PK mode, show the new mode to the
/// map and answer the player. `允许仇杀模式` comes from the server
/// declaration.
pub(crate) fn set_pk_mode(world: &mut World, name: &str, mode: i32, now: Instant) -> Vec<S2cMsg> {
    let allow_feud = world.data.pk_rules.allow_feud;
    let Some(player) = world.online.get_mut(name) else {
        return Vec::new();
    };
    let text = match crate::social::set_pk_mode(player, mode, allow_feud, now) {
        Ok(()) => {
            let player = &world.online[name];
            if let Some(map) = world.maps.get(&player.map) {
                map.broadcast(S2cMsg::NpcChanged {
                    npc: crate::world::player_view(player, &world.data),
                });
            }
            let label = match player.pk {
                crate::social::PK_MODE_PEACE => xlqy3_shared::tr!("和平"),
                crate::social::PK_MODE_DUEL => xlqy3_shared::tr!("切磋"),
                crate::social::PK_MODE_FEUD => xlqy3_shared::tr!("仇杀"),
                _ => unreachable!("validated PK mode"),
            };
            return vec![
                S2cMsg::PkUpdate {
                    pk: player.pk,
                    honor: player.honor,
                    fame: player.fame,
                },
                system_text(xlqy3_shared::tr!(fmt "切换为{label}模式")),
            ];
        }
        Err(crate::social::PkModeFailure::InvalidMode) => xlqy3_shared::tr!("无效的PK模式"),
        Err(crate::social::PkModeFailure::Cooldown) => {
            xlqy3_shared::tr!("每3分钟只能切换一次PK模式")
        }
        Err(crate::social::PkModeFailure::FeudDisabled) => {
            xlqy3_shared::tr!("本服务器不允许仇杀")
        }
        Err(crate::social::PkModeFailure::LevelTooLow) => {
            xlqy3_shared::tr!("30级以下不允许仇杀")
        }
    };
    vec![system_text(text.into())]
}

fn system_text(text: String) -> S2cMsg {
    S2cMsg::Chat {
        channel: xlqy3_shared::chat_channel::SYSTEM,
        from: String::new(),
        to: String::new(),
        text,
    }
}

#[cfg(test)]
mod tests;
