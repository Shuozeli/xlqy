//! Messages about moving and fighting.

use std::sync::atomic::Ordering;

use glam::Vec2;
use xlqy_core::{MapCoord, WorldSnapshot};

use super::world::{apply_without_screen_revision, apply_world};
use crate::{
    MovementTransportEvent, PendingActorAction, FBS_WORLD, LAST_ACTION_OUTCOME,
    LAST_ACTION_OUTCOME_SEQ, MOVEMENT_TRANSPORT_INBOX, PENDING_ANIM,
};

pub(super) fn dispatch_movement(event: &xlqy_wire::S2cKind) {
    let projection = FBS_WORLD
        .lock()
        .unwrap()
        .as_ref()
        .map(|world: &WorldSnapshot| {
            let local_id = format!("entity/player/{}", world.char.name);
            let animation = match event {
                xlqy_wire::S2cKind::PlayerSit { id } if id == &local_id => {
                    Some(PendingActorAction {
                        action: "打坐".into(),
                        direction: None,
                    })
                }
                xlqy_wire::S2cKind::PlayerRun { id, .. }
                | xlqy_wire::S2cKind::PlayerStand { id, .. }
                    if id == &local_id =>
                {
                    Some(PendingActorAction {
                        action: String::new(),
                        direction: None,
                    })
                }
                _ => None,
            };
            let movement = match event {
                xlqy_wire::S2cKind::PlayerRun {
                    id, dest_x, dest_y, ..
                } if id == &local_id => Some(MovementTransportEvent::LocalRun {
                    destination: Vec2::new(f32::from(*dest_x), f32::from(*dest_y)),
                }),
                xlqy_wire::S2cKind::PlayerRun {
                    id,
                    dest_x,
                    dest_y,
                    speed,
                    ..
                } => crate::peer_manual_run_event(
                    world,
                    id,
                    MapCoord {
                        x: i32::from(*dest_x),
                        y: i32::from(*dest_y),
                    },
                    *speed,
                )
                .map(MovementTransportEvent::PeerManual),
                xlqy_wire::S2cKind::PlayerStand { id, x, y, .. } => crate::peer_manual_stand_event(
                    world,
                    id,
                    MapCoord {
                        x: i32::from(*x),
                        y: i32::from(*y),
                    },
                )
                .map(MovementTransportEvent::PeerManual),
                _ => None,
            };
            (animation, movement)
        });
    if let Some((animation, movement)) = projection {
        if let Some(anim) = animation {
            *PENDING_ANIM.lock().unwrap() = Some(anim);
        }
        apply_without_screen_revision(event);
        if let Some(mov) = movement {
            MOVEMENT_TRANSPORT_INBOX.lock().unwrap().push(mov);
        }
    }
}

pub(super) fn dispatch_action(outcome: xlqy_wire::ActionOutcome) {
    crate::runtime::inbox::record_combat_outcome(&outcome);
    let local_anim = {
        let world = FBS_WORLD.lock().unwrap();
        world.as_ref().and_then(|w| {
            let local_id = format!("entity/player/{}", w.char.name);
            if outcome.actor_id != local_id {
                return None;
            }
            let anim = if outcome.kind == 1 {
                crate::runtime::inbox::reconcile_swing(
                    &mut crate::runtime::inbox::LOCAL_SWING.lock().unwrap(),
                    &local_id,
                    &outcome,
                )
            } else if outcome.result == 1 && outcome.kind == 3 && !outcome.ability.is_empty() {
                Some(PendingActorAction {
                    action: outcome.ability.clone(),
                    direction: Some(outcome.direction),
                })
            } else {
                None
            };
            let delay = w
                .entities
                .iter()
                .find(|e| e.id == outcome.target_id)
                .map_or(0, |e| e.resource_delay_seconds);
            Some((anim, delay))
        })
    };

    if let Some((_, delay)) = local_anim.as_ref() {
        *LAST_ACTION_OUTCOME.lock().unwrap() = Some(outcome.clone());
        LAST_ACTION_OUTCOME_SEQ.fetch_add(1, Ordering::Relaxed);
        crate::enqueue_resource_or_item_prep(&outcome, u32::from(*delay));
    }

    if outcome.critical {
        let local_name = crate::FBS_WORLD
            .lock()
            .unwrap()
            .as_ref()
            .map(|w| w.char.name.clone());
        crate::runtime::inbox::record_critical_outcome(&outcome, local_name.as_deref());
    }
    crate::assistant_messages::sync_world();
    apply_world(&xlqy_wire::S2cKind::ActionResult(outcome));
    if let Some((Some(anim), _)) = local_anim {
        *PENDING_ANIM.lock().unwrap() = Some(anim);
    }
}
