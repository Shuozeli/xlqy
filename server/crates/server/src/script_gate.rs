//! The process-wide source-script gate.
//!
//! Death scripts, reward-ledger task scripts and delayed item scripts share
//! process-wide VM state, so each holds this gate from execution through its
//! owner's durable commit. A kill keeps the gate inside its unpublished
//! `AttackPublication`, and one area skill can kill several scripted monsters
//! before any of them is published. A plain mutex then makes the caster wait
//! on the gate its own first kill holds: the session hangs for good, stops
//! heartbeating, can no longer be taken over, and every other session that
//! needs the gate hangs behind it (2026-11-23, 七星洞二层).
//!
//! The gate is therefore re-entrant per character: while any of a
//! character's handles is alive, that character acquires it again at once.
//! A character has exactly one owning task (its session or its offline-trust
//! actor), which runs its commands one at a time, so re-entry never lets two
//! concurrent executions in. Other characters still wait.
//!
//! The gate is a key among the world owner's gates (stage 3a-5,
//! `engine_host::Ctx::gate`): leases and jobs for [`KEY`] wait while a
//! character holds it, and an owner job can hand its remaining work to
//! [`KEY`] with `Ctx::after`.

use std::sync::{Arc, Weak};

use crate::world::{SharedWorld, World};

/// The gate's key among the world owner's gates; no character can be named
/// this (it starts with a NUL).
pub(crate) const KEY: &str = "\u{0}source-script-gate";

/// One shared hold of the gate; it is released when the last clone drops.
pub(crate) type ScriptGate = Arc<Hold>;

/// A character's hold on the gate.
pub(crate) struct Hold {
    world: SharedWorld,
}

impl std::fmt::Debug for Hold {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ScriptGateHold")
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        // The last hold often drops while the world is leased (a publication
        // dropped inside a job); then a short task releases the key.
        if let Some(mut lease) = self.world.try_lease() {
            lease.ctx().release(&KEY.to_owned());
            return;
        }
        let world = self.world.clone();
        match tokio::runtime::Handle::try_current() {
            Ok(runtime) => {
                runtime.spawn(async move {
                    world.lease().await.ctx().release(&KEY.to_owned());
                });
            }
            Err(_) => world.blocking_lease().ctx().release(&KEY.to_owned()),
        }
    }
}

/// The character currently holding the gate, while its handles live.
#[derive(Debug, Default)]
pub(crate) struct ScriptGateHolder {
    character: String,
    gate: Weak<Hold>,
}

impl ScriptGateHolder {
    fn held_by(&self, character: &str) -> Option<ScriptGate> {
        (self.character == character)
            .then(|| self.gate.upgrade())
            .flatten()
    }
}

/// Hold the gate for `character`, re-entering a hold it already has.
pub(crate) async fn acquire(world: &SharedWorld, character: &str) -> ScriptGate {
    let key = KEY.to_owned();
    loop {
        {
            let mut lease = world.lease().await;
            if let Some(gate) = lease.source_script_gate_holder.held_by(character) {
                return gate;
            }
            if !lease.ctx().is_gated(&key) {
                lease.ctx().gate(key.clone());
                let hold = Arc::new(Hold {
                    world: world.clone(),
                });
                lease.source_script_gate_holder = ScriptGateHolder {
                    character: character.to_owned(),
                    gate: Arc::downgrade(&hold),
                };
                return hold;
            }
        }
        // Another character holds it: wait for the release, then try again.
        drop(world.lease_for(&key).await);
    }
}

/// Run `job` on the world once no character holds the gate (the daily
/// task-reward clear must not be undone by a held script's rollback).
pub(crate) async fn when_free<R>(world: &SharedWorld, job: impl FnOnce(&mut World) -> R) -> R {
    let mut lease = world.lease_for(&KEY.to_owned()).await;
    job(&mut lease)
}

/// Whether a character holds the gate, or `None` while the world is leased.
pub(crate) fn is_held(world: &SharedWorld) -> Option<bool> {
    world
        .try_lease()
        .map(|mut lease| lease.ctx().is_gated(&KEY.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::time::Duration;

    fn shared_world() -> SharedWorld {
        crate::world::share(crate::world::World::new(
            HashMap::new(),
            crate::skills::SkillCatalogue::default(),
            crate::passability::PassabilityMap::new(),
            crate::mounts::MountCatalogue::default(),
        ))
    }

    #[tokio::test]
    async fn the_holder_re_enters_its_own_gate() {
        // Arrange
        let world = shared_world();
        let first = acquire(&world, "甲").await;

        // Act
        let second = tokio::time::timeout(Duration::from_millis(200), acquire(&world, "甲")).await;

        // Assert
        assert!(second.is_ok(), "the holder never waits on itself");
        drop(first);
    }

    #[tokio::test]
    async fn the_gate_reopens_once_every_hold_is_dropped() {
        // Arrange
        let world = shared_world();
        let first = acquire(&world, "甲").await;
        let again = acquire(&world, "甲").await;
        drop(first);
        drop(again);

        // Act
        let other = tokio::time::timeout(Duration::from_millis(200), acquire(&world, "乙")).await;

        // Assert
        assert!(other.is_ok(), "a released gate admits the next character");
    }
}
