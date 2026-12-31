//! What stays on a public map that is unloaded while nobody is on it.
//!
//! A map without players gives its monsters back ([`World::evict_idle_public_maps`])
//! and the next visitor gets them anew from the converted source tables. Two
//! kinds of them must not come anew:
//! - what an activity or a script put there: nothing would put it back;
//! - the dead that still rest: a boss rests for hours, an elite or an opened
//!   chest for one or more, and a map is unloaded after five minutes.
//!
//! These few stay in the map's list. The ten-second pass over all maps goes
//! on for them as if the map were loaded, so the clock of a dead one, and
//! what the tide takes off it, is the same whether players are there or not.
//! One that gets up on an unloaded map goes too: the next load brings it.
//!
//! [`World::evict_idle_public_maps`]: super::World::evict_idle_public_maps

use std::collections::HashMap;

use xlqy3_shared::models::{EntityState, NpcInstance, NpcSpawnOrigin};

use super::MapInstance;

/// Whether `npc` was put on its map by an activity or a script, not by the
/// map's own population. Nothing would put it back: an activity places its
/// monsters once and remembers that it did.
fn outlives_the_population(npc: &NpcInstance) -> bool {
    npc.owner_name.is_empty()
        && (npc.temporary_lifetime_secs > 0
            || npc.provenance.origin == NpcSpawnOrigin::AlwaysOpenActivity)
}

/// Whether `npc` is one of the map's own and dead for some time yet.
fn rests(npc: &NpcInstance) -> bool {
    npc.owner_name.is_empty() && npc.state == EntityState::Dead && npc.relive_timer > 0
}

impl MapInstance {
    /// Load the map's own population beside the monsters an activity has put
    /// here already. Who still rests keeps its place in it.
    pub(crate) fn load_population(&mut self, mut npcs: Vec<NpcInstance>) {
        let here = std::mem::take(&mut self.npcs).into_iter();
        let (placed, own): (Vec<_>, Vec<_>) = here.partition(outlives_the_population);
        let resting = own.into_iter().filter(rests);
        let mut resting: HashMap<_, _> = resting.map(|npc| (npc.spawn_id.clone(), npc)).collect();
        for npc in &mut npcs {
            if let Some(dead) = resting.remove(&npc.spawn_id) {
                *npc = dead;
            }
        }
        // Those that do not come from the source tables (a wild pet).
        npcs.extend(resting.into_values());
        npcs.extend(placed);
        self.set_npcs(npcs);
    }

    /// Unload the map's own population; an activity's monsters and the dead
    /// that still rest stay.
    pub(crate) fn unload_population(&mut self) {
        self.npcs
            .retain(|npc| outlives_the_population(npc) || rests(npc));
        self.npcs.shrink_to_fit();
        self.npc_index.rebuild(&self.npcs);
    }
}

#[cfg(test)]
#[path = "resting_tests.rs"]
mod tests;
