//! Source player AI after a refused basic-attack repeat.
//!
//! The original `TYPE_SPC` loop (blade2/src/KmNpc.cpp:1050-1086) keeps
//! `m_Object` after a swing: inside the strict 64x32 box it attacks again,
//! otherwise it re-runs `DoRun(m_Object)` once a second (and a refused
//! `FindPath` there attacks from where it stands). The server owns the
//! repeat and refuses it as `out-of-range` when an open route could still
//! approach (a monster stopping at dy 32 beside the player); the client then
//! performs that `DoRun` itself, through the same entity approach as a click.

use glam::Vec2;
use xlqy_core::{Entity, WorldSnapshot};

use crate::Walker;

/// Source tracking stops beyond 400x300 (`X > 400 || Y > 300`).
pub const SOURCE_TRACK_X: f32 = 400.0;
pub const SOURCE_TRACK_Y: f32 = 300.0;
/// `ActionOutcome.kind` of a basic attack and `result` of a refusal.
pub const BASIC_ATTACK_KIND: u8 = 1;
pub const REJECTED_RESULT: u8 = 2;

/// The fields of a local action outcome the chase decision reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RefusedAction<'a> {
    pub kind: u8,
    pub result: u8,
    pub reason: &'a str,
    pub actor_id: &'a str,
    pub target_id: &'a str,
}

/// The live target to approach again after `outcome`, if the source AI
/// would: the local player's basic attack was refused as out of range, the
/// actor has no other movement or interaction in hand, and the target is
/// still an attackable (`attackable`), living entity inside the tracking
/// window.
pub fn refused_repeat_target(
    outcome: RefusedAction<'_>,
    walker: &Walker,
    world: &WorldSnapshot,
    attackable: impl Fn(&WorldSnapshot, &Entity) -> bool,
) -> Option<(String, Vec2)> {
    if outcome.kind != BASIC_ATTACK_KIND
        || outcome.result != REJECTED_RESULT
        || outcome.reason != "out-of-range"
        || outcome.actor_id != format!("entity/player/{}", world.char.name)
    {
        return None;
    }
    if walker.pending.is_some()
        || walker.target.is_some()
        || walker.path_waiting
        || walker.run_active
        || walker.server_motion.is_some()
        || walker.jump.is_some()
    {
        return None;
    }
    let entity = world
        .entities
        .iter()
        .find(|entity| entity.id == outcome.target_id && entity.hp > 0 && entity.state != 8)?;
    if !attackable(world, entity) {
        return None;
    }
    let target = Vec2::new(entity.x as f32, entity.y as f32);
    let offset = target - walker.pos;
    (offset.x.abs() <= SOURCE_TRACK_X && offset.y.abs() <= SOURCE_TRACK_Y)
        .then(|| (entity.id.clone(), target))
}
