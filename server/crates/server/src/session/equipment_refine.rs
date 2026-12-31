//! 欧冶子 洗练 over the authenticated session (equipment progression v2).
//!
//! Works only while the 欧冶子 equipment window is open on the same map
//! (`world.equipment_upgrade_windows`). The pending candidate lives in
//! `world.equipment_refine_pending` until keep, discard, close or a new
//! 欧冶子 dialogue. Every action answers one `S2cEquipmentRefineState`; a roll
//! and a keep also send the inventory, and a 金 line is announced to every
//! map.
use super::projection::inventory_update;
use crate::equipment_progression::refine::{self, RefineContext};
use xlqy3_shared::equipment_refine::{EquipmentRefineAction, EquipmentRefineReject};
use xlqy3_shared::models::{PlayerState, S2cMsg};

fn context(world: &crate::world::World) -> RefineContext<'_> {
    RefineContext {
        rules: &world.data.equipment_refine,
        today: crate::inventory::source_local_day(),
    }
}

/// Handle one `C2sEquipmentRefine`; returns the messages to send in order.
pub(super) fn handle_in(
    player: &mut PlayerState,
    world: &mut crate::world::World,
    action: EquipmentRefineAction,
    lock_mask: u8,
) -> Vec<S2cMsg> {
    if !super::equipment_upgrade::window_open(&world, player) {
        world.equipment_refine_pending.remove(&player.name);
        let outcome = Some((EquipmentRefineReject::NotOpen, refine::NOT_OPEN.to_string()));
        return vec![S2cMsg::EquipmentRefineState(refine::state(
            context(&world),
            player,
            None,
            lock_mask,
            outcome,
        ))];
    }
    let pending = world.equipment_refine_pending.get(&player.name).cloned();
    let mut messages = Vec::new();
    let mut pending_after = pending.clone();
    let outcome = match action {
        EquipmentRefineAction::Preview => None,
        EquipmentRefineAction::Close => {
            world.equipment_refine_pending.remove(&player.name);
            return Vec::new();
        }
        EquipmentRefineAction::Discard => {
            if pending.is_some() {
                pending_after = None;
                Some((EquipmentRefineReject::None, refine::DISCARDED.to_string()))
            } else {
                Some((EquipmentRefineReject::NoCandidate, refine::NO_CANDIDATE.to_string()))
            }
        }
        EquipmentRefineAction::Keep => {
            if crate::social::is_red_v2(player) {
                Some((
                    EquipmentRefineReject::NotOpen,
                    xlqy3_shared::tr!("红名期间禁止洗练装备").to_string(),
                ))
            } else {
                match refine::keep(context(&world), player, pending.as_ref()) {
                    Ok(_) => {
                        pending_after = None;
                        messages.push(inventory_update(player));
                        Some((EquipmentRefineReject::None, refine::KEPT.to_string()))
                    }
                    Err(rejection) => {
                        if rejection.0 == EquipmentRefineReject::Stale {
                            pending_after = None;
                        }
                        Some(rejection)
                    }
                }
            }
        }
        EquipmentRefineAction::Roll => {
            if crate::social::is_red_v2(player) {
                Some((
                    EquipmentRefineReject::NotOpen,
                    xlqy3_shared::tr!("红名期间禁止洗练装备").to_string(),
                ))
            } else {
                let rolled = refine::roll(
                    context(&world),
                    player,
                    pending.as_ref(),
                    lock_mask,
                    &mut rand::thread_rng(),
                );
                match rolled {
                    Ok(rolled) => {
                        if let Some(text) = &rolled.broadcast {
                            for map in world.maps.values() {
                                map.broadcast(xlqy3_shared::chat_channel::announcement(text.clone()));
                            }
                        }
                        tracing::info!(
                            category = "洗练",
                            actor = %player.name,
                            text = %refine::lines_text(&rolled.pending.candidate),
                            stones = rolled.stones,
                            "equipment refine roll"
                        );
                        pending_after = Some(rolled.pending);
                        messages.push(inventory_update(player));
                        None
                    }
                    Err(rejection) => Some(rejection),
                }
            }
        }
    };
    match pending_after.as_ref() {
        Some(pending) => {
            world
                .equipment_refine_pending
                .insert(player.name.clone(), pending.clone());
        }
        None => {
            world.equipment_refine_pending.remove(&player.name);
        }
    }
    messages.insert(
        0,
        S2cMsg::EquipmentRefineState(refine::state(
            context(&world),
            player,
            pending_after.as_ref(),
            lock_mask,
            outcome,
        )),
    );
    messages
}
