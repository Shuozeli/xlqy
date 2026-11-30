//! The process-wide source-script gate (`World::source_death_script_lock`).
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

use std::sync::{Arc, Weak};

use tokio::sync::OwnedMutexGuard;

use crate::world::SharedWorld;

/// One shared hold of the gate; it is released when the last clone drops.
pub(crate) type ScriptGate = Arc<OwnedMutexGuard<()>>;

/// The character currently holding the gate, while its handles live.
#[derive(Debug, Default)]
pub(crate) struct ScriptGateHolder {
    character: String,
    gate: Weak<OwnedMutexGuard<()>>,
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
    let lock = {
        let world = world.lock().await;
        if let Some(gate) = world.source_script_gate_holder.held_by(character) {
            return gate;
        }
        world.source_death_script_lock.clone()
    };
    let gate = Arc::new(lock.lock_owned().await);
    world.lock().await.source_script_gate_holder = ScriptGateHolder {
        character: character.to_owned(),
        gate: Arc::downgrade(&gate),
    };
    gate
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::time::Duration;

    fn shared_world() -> SharedWorld {
        Arc::new(tokio::sync::Mutex::new(crate::world::World::new(
            HashMap::new(),
            crate::skills::SkillCatalogue::default(),
            crate::passability::PassabilityMap::new(),
            crate::mounts::MountCatalogue::default(),
        )))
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
