//! Lock-free shared handle to [`World`] and partitioned async map population.
//!
//! [`SharedWorld`] wraps the legacy `engine_host::Owner<World, String>`
//! alongside lock-free handles to fine-grained concurrency primitives
//! ([`crate::lock_manager::LockManager`], [`crate::v3_service::SharedV3`],
//! immutable [`GameData`], and [`SharedSimulationClock`]). Callers can acquire
//! partition locks (`LockKey::Map`, `LockKey::V3Player`, `LockKey::Player`, …)
//! and run partitioned work completely outside `world.lease()`.

use std::sync::Arc;

use xlqy3_shared::models::PlayerState;

use crate::lock_manager::{LockKey, LockPlan};
use crate::passability::SourceNpcOccupancy;

use super::map_table::ShardedMapTable;
use super::{GameData, NpcInstance, SharedSimulationClock, World};

/// Shared handle to the server world: wraps the legacy `engine_host::Owner`
/// alongside lock-free handles to fine-grained concurrency primitives
/// ([`crate::lock_manager::LockManager`], and progressively sharded subsystems)
/// so callers can acquire partition locks and run partitioned work without
/// taking a global `world.lease()`.
#[derive(Clone)]
pub struct SharedWorld {
    owner: engine_host::Owner<World, String>,
    locks: Arc<crate::lock_manager::LockManager>,
    map_table: ShardedMapTable,
    v3: crate::v3_service::SharedV3,
    data_cache: Arc<std::sync::RwLock<Option<Arc<GameData>>>>,
    simulation_clock: SharedSimulationClock,
    storage_writer: engine_persist::writer::Writer,
    mailboxes: super::mailboxes::Mailboxes,
}

impl SharedWorld {
    /// Access the database-style hierarchical Lock Manager without acquiring
    /// the global world lease.
    pub fn locks(&self) -> &Arc<crate::lock_manager::LockManager> {
        &self.locks
    }

    /// Access the per-map sharded spatial & metadata table without acquiring
    /// the global world lease.
    pub fn map_table(&self) -> &ShardedMapTable {
        &self.map_table
    }

    /// Access the XLQY 3.0 runtime service without acquiring the global world
    /// lease. Acquire [`crate::lock_manager::LockKey::V3Player`] first for
    /// multi-step player operations.
    pub fn v3(&self) -> &crate::v3_service::SharedV3 {
        &self.v3
    }

    /// Access immutable game catalogues (`passability`, `items`, `skills`,
    /// `npc_templates`, `mounts`, `source_portals`) without acquiring the
    /// global world lease after first warm-up.
    pub async fn data(&self) -> Arc<GameData> {
        if let Some(cached) = self
            .data_cache
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
        {
            return Arc::clone(cached);
        }
        let arc = Arc::clone(&self.owner.lease().await.data);
        *self
            .data_cache
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Arc::clone(&arc));
        arc
    }

    /// Access the authoritative simulation clock without acquiring the global
    /// world lease.
    pub fn simulation_clock(&self) -> &SharedSimulationClock {
        &self.simulation_clock
    }

    /// Access the durable SQLite storage writer thread without acquiring the
    /// global world lease.
    pub fn storage_writer(&self) -> &engine_persist::writer::Writer {
        &self.storage_writer
    }

    /// Access per-character cross-map mailboxes without acquiring the global
    /// world lease.
    pub(crate) fn mailboxes(&self) -> &super::mailboxes::Mailboxes {
        &self.mailboxes
    }
}

impl std::ops::Deref for SharedWorld {
    type Target = engine_host::Owner<World, String>;

    fn deref(&self) -> &Self::Target {
        &self.owner
    }
}

/// Put `world` behind its shared handle.
pub fn share(world: World) -> SharedWorld {
    for (map_id, map) in &world.maps {
        world.map_table.sync_map(map_id, map);
    }
    world.map_table.sync_online_players(&world.online);
    let locks = Arc::clone(&world.locks);
    let map_table = world.map_table.clone();
    let v3 = world.v3.clone();
    let data_cache = Arc::clone(&world.shared_data_cache);
    let simulation_clock = world.simulation_clock.clone();
    let storage_writer = world.storage_writer.clone();
    let mailboxes = world.mailboxes.clone();
    let owner = engine_host::Owner::passive_with(world, "world", Some(World::deliver_map_events));
    SharedWorld {
        owner,
        locks,
        map_table,
        v3,
        data_cache,
        simulation_clock,
        storage_writer,
        mailboxes,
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
        let needs_populate = self
            .maps
            .get(map_id)
            .is_some_and(|map| !map.populated);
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
    /// swap without doing any heavy template/passability work under the world lock.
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
        map.set_npcs(instances);
        map.populated = true;
        map.empty_since = None;
        self.sync_v3_world_bosses_on_map(map_id);
        self.sync_v3_extra_wild_pets_on_map(map_id);
        // `map.set_npcs(instances)` replaces `map.npcs`; re-sync owned pets of any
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
        if let Some(map) = self.maps.get(map_id) {
            self.map_table.sync_map(map_id, map);
        }
        tracing::info!(map = %map_id, npcs = count, "Lazily populated public map");
        true
    }
}

/// Ensure a public map's authoritative NPC population is loaded without
/// running `instantiate_map` or difficulty scaling inside `world.lease()`.
///
/// Fast path (99.9% of calls): acquires `Read(LockKey::Map(map_id))` via
/// Conservative 2PL + Wound-Wait and checks [`ShardedMapTable::is_populated`]
/// with **zero `world.lease()` calls**.
/// Slow path (unpopulated map): acquires `Write(LockKey::Map(map_id))` so
/// concurrent entrants to the same map serialize only on that map while
/// `spawn_blocking` runs completely outside `world.lease()`.
pub async fn ensure_map_populated_async(world: &SharedWorld, map_id: &str) -> bool {
    if map_id.contains('@') {
        return false;
    }
    let map_key = LockKey::Map(map_id.to_string());
    let already_populated = world
        .locks()
        .run_txn(
            || LockPlan::new().read(map_key.clone()),
            |guard| async move { world.map_table().is_populated(&guard, map_id) },
        )
        .await;
    if already_populated == Some(true) {
        return false;
    }

    let _map_guard = world
        .locks()
        .acquire(LockPlan::new().write(map_key))
        .await;
    let data = {
        let mut w = world.lease().await;
        let Some(map) = w.maps.get_mut(map_id) else {
            return false;
        };
        if map.populated {
            map.empty_since = None;
            let map_ref = w.maps.get(map_id).unwrap();
            w.map_table.sync_map(map_id, map_ref);
            return false;
        }
        Arc::clone(&w.data)
    };
    let map_name = map_id.to_string();
    let built = tokio::task::spawn_blocking(move || {
        let mut rng = rand::thread_rng();
        let mut instances = data.source_map_npcs.instantiate_map(
            &map_name,
            &data.npc_templates,
            &data.passability,
            false,
            &mut rng,
        )?;
        World::apply_v3_map_difficulty_scaling(&map_name, &mut instances);
        Ok::<Vec<NpcInstance>, anyhow::Error>(instances)
    })
    .await;
    match built {
        Ok(Ok(instances)) => {
            let mut w = world.lease().await;
            w.install_populated_map(map_id, instances)
        }
        Ok(Err(err)) => {
            tracing::error!(map = %map_id, error = %err, "Failed to lazily populate public map");
            false
        }
        Err(join_err) => {
            tracing::error!(map = %map_id, error = %join_err, "Lazy map population task panicked");
            false
        }
    }
}

/// Conservative 2PL pre-declaration for an atomic cross-map player transfer:
/// computes `Write(Map(from_map))`, `Write(Map(to_map))`, and
/// `Write(Player(player_name))` in strict canonical sorted order so concurrent
/// opposite-direction transfers (`A -> B` and `B -> A`) never deadlock.
pub fn plan_cross_map_transfer(player_name: &str, from_map: &str, to_map: &str) -> LockPlan {
    LockPlan::new()
        .write(LockKey::Map(from_map.to_string()))
        .write(LockKey::Map(to_map.to_string()))
        .write(LockKey::Player(player_name.to_string()))
}

/// Compute [`SourceNpcOccupancy`] for `map_id` outside `world.lease()` using
/// Conservative 2PL `Read(LockKey::Map(map_id))` + [`ShardedMapTable`].
/// Mounted walkers never use NPC occupancy and return immediately with 0 locks.
pub async fn path_occupancy_async(
    world: &SharedWorld,
    map_id: &str,
    mounted: bool,
) -> SourceNpcOccupancy {
    if mounted {
        return SourceNpcOccupancy::default();
    }
    let map_key = LockKey::Map(map_id.to_string());
    let fast = world
        .locks()
        .run_txn(
            || LockPlan::new().read(map_key.clone()),
            |guard| async move { world.map_table().path_occupancy(&guard, map_id, false) },
        )
        .await;
    if let Some(occ) = fast {
        return occ;
    }
    // Fallback for dynamically-inserted maps not yet synced into `map_table`.
    let w = world.lease().await;
    if let Some(map) = w.maps.get(map_id) {
        w.map_table.sync_map(map_id, map);
    }
    w.map_table.sync_online_players(&w.online);
    super::source_player_path_occupancy(&w, map_id, false)
}
