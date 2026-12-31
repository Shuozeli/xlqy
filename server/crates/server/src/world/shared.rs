//! The shared handle to [`World`], and putting the monsters on a map.

use std::sync::Arc;

use xlqy3_shared::models::PlayerState;

use super::owner::{GameCell, Lease};
use super::saves::SavingFailed;
use super::{GameData, NpcInstance, SharedSimulationClock, World};

/// Shared handle to the server world. Any thread may carry it; only the
/// game thread may open the world.
#[derive(Clone)]
pub struct SharedWorld {
    world: Arc<GameCell<World>>,
    simulation_clock: SharedSimulationClock,
}

impl SharedWorld {
    /// Open the world on the game thread. Never waits.
    pub(crate) fn open(&self) -> Lease<'_> {
        Lease::new(self.world.open())
    }

    /// [`Self::open`]; it is ready at once.
    pub async fn lease(&self) -> Lease<'_> {
        self.open()
    }

    /// The world, unless the caller already has it open.
    #[cfg(test)]
    pub(crate) fn try_lease(&self) -> Option<Lease<'_>> {
        self.world.try_open().map(Lease::new)
    }

    /// The read-only game catalogues.
    pub async fn data(&self) -> Arc<GameData> {
        Arc::clone(&self.open().data)
    }

    pub fn simulation_clock(&self) -> &SharedSimulationClock {
        &self.simulation_clock
    }

    /// Save this world's characters to `storage_url`.
    #[cfg(test)]
    pub(crate) fn save_to(&self, storage_url: &str) {
        self.open().save_through(|rules| {
            crate::storage_snapshot::SnapshotSink::start(storage_url.to_owned(), rules)
        });
    }

    /// Wait until `name`'s client may be told what its last turn did (see
    /// [`World::answer_after_saves`]). Called between a turn and the sending
    /// of its messages: only this client waits, never the game. Returns
    /// whether it is in storage; if not, the client must not hear of success
    /// and has to leave.
    pub(crate) async fn answer_may_go(&self, name: &str) -> bool {
        let Some(saved) = self.open().answers_after_saves.remove(name) else {
            return true;
        };
        saved.await.is_ok()
    }

    /// Wait until every save queued so far is in storage, for a task outside
    /// the game (a login, a deletion) that reads them. Fails with
    /// [`SavingFailed`].
    pub(crate) async fn saves_written(&self) -> anyhow::Result<()> {
        let Some(sink) = self.open().snapshot_sink() else {
            return Ok(());
        };
        sink.saved().await.map_err(|_| SavingFailed.into())
    }
}

/// Put `world` behind its shared handle. It then belongs to the first thread
/// that opens it.
pub fn share(world: World) -> SharedWorld {
    SharedWorld {
        simulation_clock: world.simulation_clock.clone(),
        world: Arc::new(GameCell::new(world)),
    }
}

impl World {
    /// Ensure a public map's authoritative NPC population is loaded in memory.
    /// Returns `true` if this call populated the map, `false` if it was already
    /// populated, is a private dungeon instance, or does not exist.
    pub fn ensure_map_populated(&mut self, map_id: &str) -> bool {
        if map_id.contains('@') {
            return false;
        }
        let needs_populate = self.maps.get(map_id).is_some_and(|map| !map.populated);
        if !needs_populate {
            if let Some(map) = self.maps.get_mut(map_id) {
                map.empty_since = None;
            }
            return false;
        }
        let mut rng = rand::thread_rng();
        match self.data.source_map_npcs.instantiate_map(
            map_id,
            &self.data.npc_templates,
            &self.data.passability,
            false,
            &mut rng,
        ) {
            Ok(mut instances) => {
                Self::apply_v3_map_difficulty_scaling(map_id, &mut instances);
                self.install_populated_map(map_id, instances)
            }
            Err(err) => {
                tracing::error!(map = %map_id, error = %err, "Failed to lazily populate public map");
                false
            }
        }
    }

    /// Install a pre-instantiated NPC population into `map_id` in O(N) memory
    /// swap without doing any heavy template/passability work on the game thread.
    pub(crate) fn install_populated_map(
        &mut self,
        map_id: &str,
        instances: Vec<NpcInstance>,
    ) -> bool {
        let Some(map) = self.maps.get_mut(map_id) else {
            return false;
        };
        if map.populated {
            map.empty_since = None;
            return false;
        }
        let count = instances.len();
        map.load_population(instances);
        map.populated = true;
        map.empty_since = None;
        self.sync_v3_world_bosses_on_map(map_id);
        self.sync_v3_extra_wild_pets_on_map(map_id);
        // `load_population` drops owned pets; re-sync owned pets of any
        // online player already registered on this map (e.g. the triggering login).
        let players_on_map: Vec<PlayerState> = self
            .online
            .values()
            .filter(|p| p.map == map_id)
            .cloned()
            .collect();
        for p in &players_on_map {
            self.sync_owned_pet(p);
        }
        tracing::info!(map = %map_id, npcs = count, "Lazily populated public map");
        true
    }
}
