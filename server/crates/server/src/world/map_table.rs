//! Per-map sharded spatial & metadata table accessible outside `world.lease()`.
//!
//! Each map partition lives behind its own `Arc<RwLock<MapShard>>`. Every
//! external reader/writer must pass a [`LockGuardSet`] proving it pre-declared
//! `LockKey::Map(map_id)` in its Conservative 2PL [`LockPlan`] and has not been
//! wounded under Wound-Wait.

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use xlqy3_shared::models::{EntityState, PlayerState};

use crate::lock_manager::{LockError, LockGuardSet, LockKey};
use crate::passability::SourceNpcOccupancy;

use super::MapInstance;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerSpatialBrief {
    pub x: u16,
    pub y: u16,
    pub dead: bool,
    pub move_running: bool,
}

/// Per-map sharded state served lock-free of the global `world.lease()`.
#[derive(Debug, Default, Clone)]
pub struct MapShard {
    pub populated: bool,
    pub pk_mode: u8,
    pub standing_npcs: Vec<(u16, u16)>,
    pub players: HashMap<String, PlayerSpatialBrief>,
}

/// Concurrent directory of per-map [`MapShard`]s.
///
/// The outer `RwLock<HashMap<..>>` is only write-locked when a new map or
/// dungeon instance is registered/removed; steady-state reads and per-map
/// updates only touch the target map's own `Arc<RwLock<MapShard>>`.
#[derive(Clone, Default)]
pub struct ShardedMapTable {
    shards: Arc<RwLock<HashMap<String, Arc<RwLock<MapShard>>>>>,
}

impl ShardedMapTable {
    pub fn new() -> Self {
        Self::default()
    }

    fn get_shard(&self, map_id: &str) -> Option<Arc<RwLock<MapShard>>> {
        let dir = self
            .shards
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        dir.get(map_id).cloned()
    }

    fn get_or_create_shard(&self, map_id: &str) -> Arc<RwLock<MapShard>> {
        if let Some(existing) = self.get_shard(map_id) {
            return existing;
        }
        let mut dir = self
            .shards
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Arc::clone(
            dir.entry(map_id.to_string())
                .or_insert_with(|| Arc::new(RwLock::new(MapShard::default()))),
        )
    }

    /// Synchronize a map's populated flag, PK mode, and standing NPC positions
    /// into its independent shard.
    pub fn sync_map(&self, map_id: &str, map: &MapInstance) {
        let shard = self.get_or_create_shard(map_id);
        let mut s = shard
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        s.populated = map.populated;
        s.pk_mode = map.pk_mode;
        s.standing_npcs.clear();
        for npc in &map.npcs {
            if npc.state == EntityState::Stand {
                s.standing_npcs.push((npc.x, npc.y));
            }
        }
    }

    /// Synchronize online player positions into their respective map shards.
    pub fn sync_online_players(&self, online: &HashMap<String, PlayerState>) {
        let mut by_map: HashMap<&str, HashMap<String, PlayerSpatialBrief>> = HashMap::new();
        for player in online.values() {
            by_map.entry(player.map.as_str()).or_default().insert(
                player.name.clone(),
                PlayerSpatialBrief {
                    x: player.x,
                    y: player.y,
                    dead: player.dead,
                    move_running: player.move_running,
                },
            );
        }
        let entries: Vec<(String, Arc<RwLock<MapShard>>)> = {
            let dir = self
                .shards
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            dir.iter().map(|(k, v)| (k.clone(), Arc::clone(v))).collect()
        };
        for (map_id, shard) in entries {
            let mut s = shard
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(players) = by_map.remove(map_id.as_str()) {
                s.players = players;
            } else if !s.players.is_empty() {
                s.players.clear();
            }
        }
        for (map_id, players) in by_map {
            let shard = self.get_or_create_shard(map_id);
            let mut s = shard
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            s.players = players;
        }
    }

    /// Mark a map as evicted/unpopulated in its shard.
    pub fn mark_evicted(&self, map_id: &str) {
        if let Some(shard) = self.get_shard(map_id) {
            let mut s = shard
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            s.populated = false;
            s.standing_npcs.clear();
        }
    }

    /// Proof-carrying check: returns `Some(true)` if `map_id` is already
    /// populated, `Some(false)` if unpopulated, or `None` if not yet registered.
    pub fn is_populated(
        &self,
        guard: &LockGuardSet,
        map_id: &str,
    ) -> Result<Option<bool>, LockError> {
        guard.verify_read(&LockKey::Map(map_id.to_string()))?;
        Ok(self.get_shard(map_id).map(|shard| {
            shard
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .populated
        }))
    }

    /// Proof-carrying path occupancy read: builds [`SourceNpcOccupancy`] for
    /// `map_id` using ONLY this map's shard (zero `world.lease()` contention!).
    ///
    /// Returns `Ok(None)` if the map shard has not been synced yet (allowing
    /// unit tests that construct bare `World` maps to fall back safely).
    pub fn path_occupancy(
        &self,
        guard: &LockGuardSet,
        map_id: &str,
        mounted: bool,
    ) -> Result<Option<SourceNpcOccupancy>, LockError> {
        guard.verify_read(&LockKey::Map(map_id.to_string()))?;
        if mounted {
            return Ok(Some(SourceNpcOccupancy::default()));
        }
        let Some(shard) = self.get_shard(map_id) else {
            return Ok(None);
        };
        let s = shard
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut occupancy = SourceNpcOccupancy::default();
        for &(x, y) in &s.standing_npcs {
            occupancy.mark(x, y);
        }
        for p in s.players.values() {
            if !p.dead && !p.move_running {
                occupancy.mark(p.x, p.y);
            }
        }
        Ok(Some(occupancy))
    }
}
