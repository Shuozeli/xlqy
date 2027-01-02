//! Shared projection of server-authored `ActionResult` frames.
//! Keeps ephemeral presentation outside the durable world snapshot.

use std::sync::atomic::Ordering;

use crate::runtime::inbox::{
    self, accepted_local_appearance_action, accepted_local_basic_attack_action, PendingActorAction,
    FBS_WORLD, LAST_ACTION_OUTCOME, LAST_ACTION_OUTCOME_SEQ, PENDING_ANIM,
};

use super::world;

struct LocalProjection {
    animation: Option<PendingActorAction>,
    target_resource_delay_seconds: u8,
}

fn project_local(
    world: &xlqy_core::WorldSnapshot,
    outcome: &xlqy_wire::ActionOutcome,
) -> Option<LocalProjection> {
    if outcome.actor_id != format!("entity/player/{}", world.char.name) {
        return None;
    }
    Some(LocalProjection {
        animation: accepted_local_basic_attack_action(world, outcome)
            .or_else(|| accepted_local_appearance_action(world, outcome)),
        target_resource_delay_seconds: world
            .entities
            .iter()
            .find(|entity| entity.id == outcome.target_id)
            .map_or(0, |entity| entity.resource_delay_seconds),
    })
}

pub(super) fn dispatch(outcome: xlqy_wire::ActionOutcome, send: fn(&[u8])) {
    inbox::record_combat_outcome(&outcome);
    #[cfg(target_arch = "wasm32")]
    crate::action_observation::record(&outcome);
    // Derive local animation and resource timing from the pre-event world.
    // Drop that lock before touching presentation queues or applying the
    // authoritative event.
    let (local_name, local) = {
        let world = FBS_WORLD.lock().unwrap();
        let name = world.as_ref().map(|w| w.char.name.clone());
        let proj = world
            .as_ref()
            .and_then(|world| project_local(world, &outcome));
        (name, proj)
    };
    inbox::record_critical_outcome(&outcome, local_name.as_deref());

    if let Some(local) = local.as_ref() {
        *LAST_ACTION_OUTCOME.lock().unwrap() = Some(outcome.clone());
        LAST_ACTION_OUTCOME_SEQ.fetch_add(1, Ordering::Relaxed);
        if let Some(feedback) = crate::resource_presentation::feedback_from_action(
            outcome.kind,
            outcome.result,
            &outcome.reason,
            &outcome.actor_id,
            &outcome.target_id,
            &outcome.skill_id,
            outcome.direction,
            &outcome.ability,
            local.target_resource_delay_seconds,
        ) {
            crate::resource_presentation::enqueue(feedback);
        }
        if let Some(feedback) = crate::item_preparation::feedback_from_action(
            outcome.kind,
            outcome.result,
            &outcome.reason,
            &outcome.item_name,
        ) {
            crate::item_preparation::enqueue(feedback);
        }
    }

    crate::assistant_messages::sync_world();
    world::apply(&xlqy_wire::S2cKind::ActionResult(outcome), send);
    if let Some(animation) = local.and_then(|local| local.animation) {
        *PENDING_ANIM.lock().unwrap() = Some(animation);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world() -> xlqy_core::WorldSnapshot {
        let mut world = xlqy_core::WorldSnapshot::default();
        world.char.name = "少侠".into();
        world
    }

    fn outcome(actor_id: &str, kind: u8, result: u8, ability: &str) -> xlqy_wire::ActionOutcome {
        xlqy_wire::ActionOutcome {
            kind,
            result,
            actor_id: actor_id.into(),
            target_id: "entity/resource/ore".into(),
            ability: ability.into(),
            item_name: String::new(),
            quantity: 0,
            skill_id: String::new(),
            client_action_id: 0,
            target_x: 0,
            target_y: 0,
            direction: 6,
            target_life: 1,
            target_life_max: 1,
            critical: false,
            reason: String::new(),
        }
    }

    #[test]
    fn accepted_local_basic_attack_keeps_server_action_and_facing() {
        let source = world();
        let attack = outcome("entity/player/少侠", 1, 1, "攻02");
        let projection = project_local(&source, &attack).unwrap();
        assert_eq!(
            projection.animation,
            Some(PendingActorAction {
                action: "攻02".into(),
                direction: Some(6),
            })
        );
    }

    #[test]
    fn accepted_local_appearance_keeps_server_action_and_facing() {
        let source = world();
        let appearance = outcome("entity/player/少侠", 3, 1, "吹笛子");
        let projection = project_local(&source, &appearance).unwrap();
        assert_eq!(
            projection.animation,
            Some(PendingActorAction {
                action: "吹笛子".into(),
                direction: Some(6),
            })
        );
    }

    #[test]
    fn rejected_local_attack_is_observable_without_starting_an_animation() {
        let source = world();
        let rejected = outcome("entity/player/少侠", 1, 2, "攻01");
        let projection = project_local(&source, &rejected).unwrap();
        assert!(projection.animation.is_none());
    }

    #[test]
    fn peer_result_does_not_change_local_action_diagnostics() {
        let source = world();
        let peer = outcome("entity/player/同伴", 1, 1, "攻01");
        let projection = project_local(&source, &peer);
        assert!(projection.is_none());
    }

    #[test]
    fn local_resource_result_uses_the_target_source_delay() {
        let mut source = world();
        source.entities.push(xlqy_core::Entity {
            id: "entity/resource/ore".into(),
            resource_delay_seconds: 5,
            ..Default::default()
        });
        let mut gathering = outcome("entity/player/少侠", 3, 1, "采矿");
        gathering.skill_id = "生活/挖矿".into();
        gathering.reason = "preparing".into();

        let projection = project_local(&source, &gathering).unwrap();
        let feedback = crate::resource_presentation::feedback_from_action(
            gathering.kind,
            gathering.result,
            &gathering.reason,
            &gathering.actor_id,
            &gathering.target_id,
            &gathering.skill_id,
            gathering.direction,
            &gathering.ability,
            projection.target_resource_delay_seconds,
        );

        assert!(projection.animation.is_none());
        assert_eq!(projection.target_resource_delay_seconds, 5);
        assert_eq!(feedback.unwrap().target_id, "entity/resource/ore");
    }
}
