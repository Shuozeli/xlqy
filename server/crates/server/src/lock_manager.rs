//! Database-style hierarchical Lock Manager for fine-grained concurrency.
//!
//! Replaces monolithic global `world.lease()` contention with per-resource
//! Shared (`S`) / Exclusive (`X`) locks keyed by [`LockKey`].
//!
//! Deadlock-freedom is guaranteed by construction: every multi-key
//! [`LockRequest`] deduplicates keys (upgrading `Shared + Exclusive` to
//! `Exclusive`) and acquires them in strict canonical [`Ord`] order
//! (`GlobalScript < Map < Player < Party < Guild < Trade < V3Player`), making
//! circular wait mathematically impossible.
//!
//! Idle keys are held via [`std::sync::Weak`] references in the lock table and
//! reclaimed automatically as soon as their last [`LockGuardSet`] drops.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};
use tokio::sync::{OwnedRwLockReadGuard, OwnedRwLockWriteGuard, RwLock};

/// Warn if a single partition lock set is held longer than this threshold.
const LONG_HOLD_WARN_MS: u64 = 100;

/// Typed lockable resource in canonical deadlock-free acquisition order.
///
/// Variant declaration order defines the global lock hierarchy:
/// `GlobalScript < Map < Player < Party < Guild < Trade < V3Player`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LockKey {
    /// Process-wide global scripts, events, and world sieges.
    GlobalScript,
    /// A single map's spatial, NPC, and floor-item state.
    Map(String),
    /// A single character's authoritative state.
    Player(String),
    /// A party / team group.
    Party(u64),
    /// A guild.
    Guild(String),
    /// A direct trade session.
    Trade(u64),
    /// A player's XLQY 3.0 economy / infinite-bag / gacha state.
    V3Player(String),
}

/// Lock compatibility mode (`S` allows concurrent readers; `X` is exclusive).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockMode {
    Shared,
    Exclusive,
}

impl LockMode {
    fn upgrade(self, other: Self) -> Self {
        match (self, other) {
            (Self::Exclusive, _) | (_, Self::Exclusive) => Self::Exclusive,
            (Self::Shared, Self::Shared) => Self::Shared,
        }
    }
}

/// A batch of resource locks to acquire atomically in canonical sorted order.
#[derive(Debug, Default, Clone)]
pub struct LockRequest {
    entries: BTreeMap<LockKey, LockMode>,
}

impl LockRequest {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn shared(mut self, key: LockKey) -> Self {
        self.add(key, LockMode::Shared);
        self
    }

    pub fn exclusive(mut self, key: LockKey) -> Self {
        self.add(key, LockMode::Exclusive);
        self
    }

    pub fn add(&mut self, key: LockKey, mode: LockMode) {
        self.entries
            .entry(key)
            .and_modify(|existing| *existing = existing.upgrade(mode))
            .or_insert(mode);
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }
}

enum HeldGuard {
    Shared(#[allow(dead_code)] OwnedRwLockReadGuard<()>),
    Exclusive(#[allow(dead_code)] OwnedRwLockWriteGuard<()>),
}

/// RAII guard holding one or more partition locks in canonical order.
/// Releases locks in reverse acquisition order when dropped.
pub struct LockGuardSet {
    manager: Arc<LockManager>,
    keys: Vec<LockKey>,
    guards: Vec<HeldGuard>,
    acquired_at: Instant,
}

impl LockGuardSet {
    pub fn keys(&self) -> &[LockKey] {
        &self.keys
    }

    pub fn held_duration(&self) -> Duration {
        self.acquired_at.elapsed()
    }
}

impl Drop for LockGuardSet {
    fn drop(&mut self) {
        // Release in reverse canonical order.
        while self.guards.pop().is_some() {}
        let held_us = self.acquired_at.elapsed().as_micros() as u64;
        update_max(&self.manager.peak_hold_us, held_us);
        self.manager.active_sets.fetch_sub(1, Ordering::Relaxed);
        if held_us >= LONG_HOLD_WARN_MS * 1_000 {
            tracing::warn!(
                held_ms = held_us / 1_000,
                keys = ?self.keys,
                "lock_manager: partition lock held too long"
            );
        }
    }
}

/// Point-in-time telemetry snapshot of the [`LockManager`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LockManagerStats {
    pub active_sets: u64,
    pub total_acquires: u64,
    pub table_entries: usize,
    pub peak_wait_us: u64,
    pub peak_hold_us: u64,
}

/// Concurrent, deadlock-free database-style lock manager.
pub struct LockManager {
    table: Mutex<HashMap<LockKey, Weak<RwLock<()>>>>,
    active_sets: AtomicU64,
    total_acquires: AtomicU64,
    peak_wait_us: AtomicU64,
    peak_hold_us: AtomicU64,
}

impl Default for LockManager {
    fn default() -> Self {
        Self::new()
    }
}

impl LockManager {
    pub fn new() -> Self {
        Self {
            table: Mutex::new(HashMap::new()),
            active_sets: AtomicU64::new(0),
            total_acquires: AtomicU64::new(0),
            peak_wait_us: AtomicU64::new(0),
            peak_hold_us: AtomicU64::new(0),
        }
    }

    fn resolve_locks(&self, request: &LockRequest) -> Vec<(LockKey, LockMode, Arc<RwLock<()>>)> {
        let mut table = self
            .table
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if table.len() > 256 && table.len().is_power_of_two() {
            table.retain(|_, weak| weak.strong_count() > 0);
        }
        request
            .entries
            .iter()
            .map(|(key, &mode)| {
                let lock = table
                    .get(key)
                    .and_then(Weak::upgrade)
                    .unwrap_or_else(|| {
                        let fresh = Arc::new(RwLock::new(()));
                        table.insert(key.clone(), Arc::downgrade(&fresh));
                        fresh
                    });
                (key.clone(), mode, lock)
            })
            .collect()
    }

    /// Acquire every lock in `request` in strict canonical [`LockKey`] order.
    pub async fn acquire(self: &Arc<Self>, request: LockRequest) -> LockGuardSet {
        let wait_started = Instant::now();
        let resolved = self.resolve_locks(&request);
        let mut keys = Vec::with_capacity(resolved.len());
        let mut guards = Vec::with_capacity(resolved.len());
        for (key, mode, lock) in resolved {
            let guard = match mode {
                LockMode::Shared => HeldGuard::Shared(lock.read_owned().await),
                LockMode::Exclusive => HeldGuard::Exclusive(lock.write_owned().await),
            };
            keys.push(key);
            guards.push(guard);
        }
        let wait_us = wait_started.elapsed().as_micros() as u64;
        update_max(&self.peak_wait_us, wait_us);
        self.total_acquires.fetch_add(1, Ordering::Relaxed);
        self.active_sets.fetch_add(1, Ordering::Relaxed);
        LockGuardSet {
            manager: Arc::clone(self),
            keys,
            guards,
            acquired_at: Instant::now(),
        }
    }

    /// Non-blocking all-or-nothing acquisition in canonical order.
    pub fn try_acquire(self: &Arc<Self>, request: LockRequest) -> Option<LockGuardSet> {
        let resolved = self.resolve_locks(&request);
        let mut keys = Vec::with_capacity(resolved.len());
        let mut guards = Vec::with_capacity(resolved.len());
        for (key, mode, lock) in resolved {
            let guard = match mode {
                LockMode::Shared => HeldGuard::Shared(lock.try_read_owned().ok()?),
                LockMode::Exclusive => HeldGuard::Exclusive(lock.try_write_owned().ok()?),
            };
            keys.push(key);
            guards.push(guard);
        }
        self.total_acquires.fetch_add(1, Ordering::Relaxed);
        self.active_sets.fetch_add(1, Ordering::Relaxed);
        Some(LockGuardSet {
            manager: Arc::clone(self),
            keys,
            guards,
            acquired_at: Instant::now(),
        })
    }

    pub async fn acquire_shared(self: &Arc<Self>, key: LockKey) -> LockGuardSet {
        self.acquire(LockRequest::new().shared(key)).await
    }

    pub async fn acquire_exclusive(self: &Arc<Self>, key: LockKey) -> LockGuardSet {
        self.acquire(LockRequest::new().exclusive(key)).await
    }

    pub fn stats(&self) -> LockManagerStats {
        let table_entries = self
            .table
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .len();
        LockManagerStats {
            active_sets: self.active_sets.load(Ordering::Relaxed),
            total_acquires: self.total_acquires.load(Ordering::Relaxed),
            table_entries,
            peak_wait_us: self.peak_wait_us.load(Ordering::Relaxed),
            peak_hold_us: self.peak_hold_us.load(Ordering::Relaxed),
        }
    }
}

fn update_max(slot: &AtomicU64, value: u64) {
    let mut current = slot.load(Ordering::Relaxed);
    while value > current {
        match slot.compare_exchange_weak(current, value, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => break,
            Err(actual) => current = actual,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    #[tokio::test]
    async fn shared_locks_allow_concurrent_readers_while_exclusive_blocks() {
        let lm = Arc::new(LockManager::new());
        let r1 = lm.acquire_shared(LockKey::Map("杭州城".into())).await;
        let r2 = lm.acquire_shared(LockKey::Map("杭州城".into())).await;
        assert!(lm
            .try_acquire(LockRequest::new().exclusive(LockKey::Map("杭州城".into())))
            .is_none());
        // Disjoint map is completely unaffected!
        let other = lm
            .try_acquire(LockRequest::new().exclusive(LockKey::Map("花雨洞二层".into())))
            .expect("disjoint map lock must succeed immediately");
        drop(r1);
        drop(r2);
        drop(other);
        assert!(lm
            .try_acquire(LockRequest::new().exclusive(LockKey::Map("杭州城".into())))
            .is_some());
    }

    #[tokio::test]
    async fn canonical_ordering_prevents_deadlock_under_reversed_multi_key_requests() {
        let lm = Arc::new(LockManager::new());
        let completed = Arc::new(AtomicUsize::new(0));
        let mut tasks = Vec::new();
        for i in 0..32usize {
            let lm = Arc::clone(&lm);
            let completed = Arc::clone(&completed);
            tasks.push(tokio::spawn(async move {
                for _ in 0..50 {
                    // Alternate insertion order (A then B vs B then A, Map vs Player).
                    let req = if i % 2 == 0 {
                        LockRequest::new()
                            .exclusive(LockKey::Player("高启强".into()))
                            .exclusive(LockKey::Player("卡拉".into()))
                            .shared(LockKey::Map("花雨洞二层".into()))
                    } else {
                        LockRequest::new()
                            .exclusive(LockKey::Player("卡拉".into()))
                            .shared(LockKey::Map("花雨洞二层".into()))
                            .exclusive(LockKey::Player("高启强".into()))
                    };
                    let guard = lm.acquire(req).await;
                    assert_eq!(
                        guard.keys(),
                        &[
                            LockKey::Map("花雨洞二层".into()),
                            LockKey::Player("卡拉".into()),
                            LockKey::Player("高启强".into()),
                        ]
                    );
                    tokio::task::yield_now().await;
                    completed.fetch_add(1, Ordering::Relaxed);
                }
            }));
        }
        tokio::time::timeout(Duration::from_secs(5), async {
            for t in tasks {
                t.await.unwrap();
            }
        })
        .await
        .expect("canonical lock ordering must never deadlock");
        assert_eq!(completed.load(Ordering::Relaxed), 32 * 50);
        assert_eq!(lm.stats().active_sets, 0);
    }

    #[tokio::test]
    async fn duplicate_key_upgrades_shared_to_exclusive() {
        let lm = Arc::new(LockManager::new());
        let req = LockRequest::new()
            .shared(LockKey::Player("甲".into()))
            .exclusive(LockKey::Player("甲".into()));
        assert_eq!(req.len(), 1);
        let guard = lm.acquire(req).await;
        // Must hold Exclusive, so even a Shared reader cannot enter.
        assert!(lm
            .try_acquire(LockRequest::new().shared(LockKey::Player("甲".into())))
            .is_none());
        drop(guard);
    }

    #[tokio::test]
    async fn v3_and_read_only_world_handles_do_not_block_on_global_world_lease() {
        let world = crate::world::share(crate::world::World::new(
            std::collections::HashMap::new(),
            crate::skills::SkillCatalogue::default(),
            crate::passability::PassabilityMap::new(),
            Default::default(),
        ));
        // Hold the global world lease continuously.
        let _global_hold = world.lease().await;

        // V3 economy/status queries, LockManager, GameData, and simulation_clock
        // must all complete promptly without waiting for the global world lease.
        let result = tokio::time::timeout(Duration::from_millis(200), async {
            let _v3_guard = world
                .locks()
                .acquire_exclusive(LockKey::V3Player("高启强".into()))
                .await;
            let now_ms = world.simulation_clock().unix_time_ms();
            let _items_count = world.data().items.len();
            let player = xlqy3_shared::models::PlayerState {
                name: "高启强".into(),
                level: 60,
                ..Default::default()
            };
            let st = world
                .v3()
                .lock()
                .build_wire_state(&player, now_ms, true, String::new());
            st.ok
        })
        .await
        .expect("V3 + lock_manager + GameData must not block behind world.lease()");
        assert!(result);
    }

    #[tokio::test]
    async fn disjoint_map_population_locks_do_not_block_each_other_or_world_lease() {
        let mut raw = crate::world::World::new(
            std::collections::HashMap::new(),
            crate::skills::SkillCatalogue::default(),
            crate::passability::PassabilityMap::new(),
            Default::default(),
        );
        raw.maps.insert(
            "杭州城".into(),
            crate::world::MapInstance::new("杭州城".into()),
        );
        raw.maps.insert(
            "武夷山秘道".into(),
            crate::world::MapInstance::new("武夷山秘道".into()),
        );
        let world = crate::world::share(raw);

        // Hold Exclusive Map lock on 武夷山秘道 (simulating slow lazy map population).
        let _map_a = world
            .locks()
            .acquire_exclusive(LockKey::Map("武夷山秘道".into()))
            .await;

        // Disjoint map 杭州城 and global world.lease() must both proceed immediately.
        tokio::time::timeout(Duration::from_millis(200), async {
            let _ = crate::world::ensure_map_populated_async(&world, "杭州城").await;
            let lease = world.lease().await;
            assert!(lease.maps.contains_key("杭州城"));
        })
        .await
        .expect("disjoint map population and world.lease() must not block on another map's lock");
    }
}
