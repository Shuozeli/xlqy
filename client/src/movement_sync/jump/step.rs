//! `walk_system` entry: take off on a requested ground point, then let
//! `OnJump` own the hero until it lands.

use bevy::prelude::*;

use super::super::{MapGrid, Walker};
use super::update;
use crate::net;
use crate::runtime::inbox::{FBS_WORLD, FBS_WORLD_REVISION};

/// Returns whether the hero is in the air after this frame (the caller then
/// skips its own Run handling, as `DoRun` returns in NPC_JUMP).
pub(crate) fn step(walker: &mut Walker, grid: &MapGrid, now: f64, delta: f32) -> bool {
    if let Some(dest) = walker.requested_jump.take() {
        let world = FBS_WORLD.lock().unwrap().clone().unwrap_or_default();
        let started = update::start(walker, &world, grid, dest, now, &mut |bytes| {
            net::send_bytes(&bytes)
        });
        if let Some(text) = started.err().and_then(|refusal| refusal.system_text()) {
            // KmSpc::SendSysMsg: a local system line, no server round trip.
            let mut world = FBS_WORLD.lock().unwrap();
            if let Some(world) = world.as_mut() {
                let actor = format!("entity/player/{}", world.char.name);
                if xlqy_core::action_feedback::record_rejection(world, &actor, text) {
                    FBS_WORLD_REVISION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
            }
        }
    }
    for (x, y) in update::advance(walker, delta) {
        net::send_move(x, y);
    }
    walker.jump.is_some()
}
