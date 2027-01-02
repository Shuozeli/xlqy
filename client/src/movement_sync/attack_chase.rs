//! Source player AI after a refused basic-attack repeat
//! (`xlqy_movement::refused_repeat_target`): this client's outcome inbox.

use bevy::prelude::Vec2;

use super::Walker;
use crate::entity_interaction::world_entity_interaction;
use crate::runtime::inbox::{FBS_WORLD, LAST_ACTION_OUTCOME, LAST_ACTION_OUTCOME_SEQ};

#[cfg(test)]
use xlqy_movement::{BASIC_ATTACK_KIND, REJECTED_RESULT};

/// The live target to approach again after `outcome`, if the source AI
/// would (see `xlqy_movement::refused_repeat_target`).
pub(crate) fn refused_repeat_target(
    outcome: &xlqy_wire::ActionOutcome,
    walker: &Walker,
    world: &xlqy_core::WorldSnapshot,
) -> Option<(String, Vec2)> {
    let refused = xlqy_movement::RefusedAction {
        kind: outcome.kind,
        result: outcome.result,
        reason: &outcome.reason,
        actor_id: &outcome.actor_id,
        target_id: &outcome.target_id,
    };
    xlqy_movement::refused_repeat_target(refused, walker, world, |world, entity| {
        world_entity_interaction(world, entity) == Some("attack")
    })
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
            critical: false,
            reason: "out-of-range".into(),
        }
    }

    fn standing_at(pos: Vec2) -> Walker {
        Walker::from(xlqy_movement::Walker {
            pos,
            have_pos: true,
            ..Default::default()
        })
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
