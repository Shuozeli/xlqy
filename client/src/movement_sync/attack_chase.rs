//! Source player AI after a refused basic-attack repeat.
//!
//! The original `TYPE_SPC` loop (blade2/src/KmNpc.cpp:1050-1086) keeps
//! `m_Object` after a swing: inside the strict 64x32 box it attacks again,
//! otherwise it re-runs `DoRun(m_Object)` once a second (and a refused
//! `FindPath` there attacks from where it stands). The server owns the
//! repeat and refuses it as `out-of-range` when an open route could still
//! approach (a monster stopping at dy 32 beside the player); the client then
//! performs that `DoRun` itself, through the same entity approach as a click.

use bevy::prelude::Vec2;

use super::Walker;
use crate::entity_interaction::world_entity_interaction;
use crate::runtime::inbox::{FBS_WORLD, LAST_ACTION_OUTCOME, LAST_ACTION_OUTCOME_SEQ};

/// Source tracking stops beyond 400x300 (`X > 400 || Y > 300`).
const SOURCE_TRACK_X: f32 = 400.0;
const SOURCE_TRACK_Y: f32 = 300.0;
const BASIC_ATTACK_KIND: u8 = 1;
const REJECTED_RESULT: u8 = 2;

/// The live target to approach again after `outcome`, if the source AI
/// would: the local player's basic attack was refused as out of range, the
/// actor has no other movement or interaction in hand, and the target is
/// still an attackable, living entity inside the tracking window.
pub(crate) fn refused_repeat_target(
    outcome: &xlqy_wire::ActionOutcome,
    walker: &Walker,
    world: &xlqy_core::WorldSnapshot,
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
    if world_entity_interaction(world, entity) != Some("attack") {
        return None;
    }
    let target = Vec2::new(entity.x as f32, entity.y as f32);
    let offset = target - walker.pos;
    (offset.x.abs() <= SOURCE_TRACK_X && offset.y.abs() <= SOURCE_TRACK_Y)
        .then(|| (entity.id.clone(), target))
}

/// Consume a new local action outcome once; the refused repeat's target to
/// approach again (the caller runs the same entity approach as a click).
pub(crate) fn refused_repeat_chase(walker: &mut Walker) -> Option<(String, Vec2)> {
    let seq = LAST_ACTION_OUTCOME_SEQ.load(std::sync::atomic::Ordering::Relaxed);
    let seen = walker.chase_seen_seq.replace(seq);
    if seen.is_none_or(|seen| seen == seq) {
        return None;
    }
    let outcome = LAST_ACTION_OUTCOME.lock().unwrap().clone()?;
    let world = FBS_WORLD.lock().unwrap();
    world
        .as_ref()
        .and_then(|world| refused_repeat_target(&outcome, walker, world))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world() -> xlqy_core::WorldSnapshot {
        let mut world = xlqy_core::WorldSnapshot::default();
        world.char.name = "测试".into();
        world.entities.push(xlqy_core::Entity {
            id: "entity/npc/bear".into(),
            kind: "enemy".into(),
            hp: 955,
            state: 3,
            x: 14_880,
            y: 6_704,
            ..Default::default()
        });
        world
    }

    fn refused() -> xlqy_wire::ActionOutcome {
        xlqy_wire::ActionOutcome {
            kind: BASIC_ATTACK_KIND,
            result: REJECTED_RESULT,
            actor_id: "entity/player/测试".into(),
            target_id: "entity/npc/bear".into(),
            ability: "攻01".into(),
            item_name: String::new(),
            quantity: 0,
            skill_id: String::new(),
            client_action_id: 0,
            target_x: 14_880,
            target_y: 6_704,
            direction: 5,
            target_life: 0,
            target_life_max: 0,
            reason: "out-of-range".into(),
        }
    }

    fn standing_at(pos: Vec2) -> Walker {
        Walker {
            pos,
            have_pos: true,
            ..Default::default()
        }
    }

    #[test]
    fn a_refused_repeat_beside_the_monster_runs_at_it_again() {
        // Arrange: 黑熊 stopped at dx 32, dy 32 (its own chase stops at dy 32,
        // outside the player's strict dy < 32) and kept hitting back.
        let walker = standing_at(Vec2::new(14_848.0, 6_736.0));

        // Act
        let chase = refused_repeat_target(&refused(), &walker, &world());

        // Assert
        assert_eq!(
            chase,
            Some(("entity/npc/bear".into(), Vec2::new(14_880.0, 6_704.0)))
        );
    }

    #[test]
    fn a_player_already_moving_elsewhere_is_not_redirected() {
        // Arrange
        let mut walker = standing_at(Vec2::new(14_848.0, 6_736.0));
        walker.target = Some(Vec2::new(14_000.0, 6_736.0));

        // Act
        let chase = refused_repeat_target(&refused(), &walker, &world());

        // Assert
        assert_eq!(chase, None);
    }

    #[test]
    fn other_refusals_and_far_or_dead_targets_are_not_chased() {
        // Arrange
        let walker = standing_at(Vec2::new(14_848.0, 6_736.0));
        let mut busy = refused();
        busy.reason = "attack-recovery".into();
        let far = standing_at(Vec2::new(14_000.0, 6_736.0));
        let mut dead = world();
        dead.entities[0].hp = 0;

        // Act
        let results = [
            refused_repeat_target(&busy, &walker, &world()),
            refused_repeat_target(&refused(), &far, &world()),
            refused_repeat_target(&refused(), &walker, &dead),
        ];

        // Assert
        assert_eq!(results, [None, None, None]);
    }
}
