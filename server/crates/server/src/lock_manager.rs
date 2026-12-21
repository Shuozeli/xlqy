//! Database-style Conservative 2PL Lock Manager with Timestamp-Based
//! **Wound-Wait** Deadlock Prevention & Priority Preemption.
//!
//! ## Core Guarantees
//! 1. **Pre-declared Read/Write Lock Plans ([`LockPlan`] / [`LockRequest`])**:
//!    Every transaction computes its complete set of `Read` (`Shared`) and
//!    `Write` (`Exclusive`) [`LockKey`]s *before* acquiring any lock. Duplicate
//!    keys automatically upgrade (`Shared + Exclusive -> Exclusive`) and are
//!    sorted into strict canonical [`Ord`] order:
//!    `GlobalScript < Map < Player < Party < Guild < Trade < V3Player`.
//! 2. **Timestamp-Based Transaction Priority & Wound-Wait**:
//!    Each transaction receives a monotonically increasing [`TxnPriority`]
//!    `(ts, txn_id)` at start. Smaller `ts` = older = **higher priority**.
//!    - If an **older** transaction (`ts_i < ts_j`) conflicts with a younger
//!      holder `T_j`, `T_i` **wounds** `T_j` (preempts it). `T_j` observes
//!      [`LockGuardSet::is_wounded`] / [`LockGuardSet::wounded`], drops its
//!      locks cleanly, and retries via [`LockManager::run_txn`] while
//!      **preserving its original `ts_j`** (guaranteeing zero starvation).
//!    - If a **younger** transaction (`ts_i > ts_j`) conflicts with an older
//!      holder `T_j`, `T_i` **waits** in priority order until `T_j` releases.
//! 3. **Automatic Idle Key Reclamation & Cancellation Safety**:
//!    Lock slots are held via [`Weak`] in the global table and reclaimed once
//!    the last holder/waiter drops. Cancelling an in-flight `acquire_txn`
//!    future cleanly unregisters its waiter and wakes the next compatible
//!    waiter.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};
use tokio::sync::Notify;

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

/// Lock compatibility mode (`Shared` = Read lock; `Exclusive` = Write lock).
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

    fn compatible_with(self, other: Self) -> bool {
        matches!((self, other), (Self::Shared, Self::Shared))
    }
}

/// Timestamp-based transaction priority for Wound-Wait.
///
/// Smaller `(ts, txn_id)` = **older** = **higher priority**.
/// Retrying a wounded transaction MUST preserve its original `TxnPriority` so
/// it eventually ages to highest priority (zero starvation).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TxnPriority {
    pub ts: u64,
    pub txn_id: u64,
}

/// Error returned when a transaction is preempted (wounded) by an older,
/// higher-priority transaction under Wound-Wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockError {
    Wounded { by_txn: u64 },
}

impl std::fmt::Display for LockError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Wounded { by_txn } => {
                write!(f, "transaction wounded by older transaction #{by_txn}")
            }
        }
    }
}

impl std::error::Error for LockError {}

/// A pre-declared batch of Read (`Shared`) and Write (`Exclusive`) locks to
/// acquire in canonical sorted [`LockKey`] order.
#[derive(Debug, Default, Clone)]
pub struct LockRequest {
    entries: BTreeMap<LockKey, LockMode>,
}

/// Alias emphasizing Conservative 2PL pre-declaration ("compute all read/write
/// locks before mutating state").
pub type LockPlan = LockRequest;

impl LockRequest {
    pub fn new() -> Self {
        Self::default()
    }

    /// Pre-declare a Read (`Shared`) lock on `key`.
    pub fn read(mut self, key: LockKey) -> Self {
        self.add(key, LockMode::Shared);
        self
    }

    /// Pre-declare a Write (`Exclusive`) lock on `key`.
    pub fn write(mut self, key: LockKey) -> Self {
        self.add(key, LockMode::Exclusive);
        self
    }

    /// Alias for [`Self::read`].
    pub fn shared(self, key: LockKey) -> Self {
        self.read(key)
    }

    /// Alias for [`Self::write`].
    pub fn exclusive(self, key: LockKey) -> Self {
        self.write(key)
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

    pub fn iter(&self) -> impl Iterator<Item = (&LockKey, &LockMode)> {
        self.entries.iter()
    }
}

struct WoundState {
    wounded_by: AtomicU64,
    notify: Notify,
}

impl WoundState {
    fn new() -> Self {
        Self {
            wounded_by: AtomicU64::new(0),
            notify: Notify::new(),
        }
    }

    fn mark_wounded(&self, by_txn: u64) -> bool {
        let was_fresh = self
            .wounded_by
            .compare_exchange(0, by_txn, Ordering::AcqRel, Ordering::Acquire)
            .is_ok();
        self.notify.notify_waiters();
        was_fresh
    }

    fn wounded_by_opt(&self) -> Option<u64> {
        let id = self.wounded_by.load(Ordering::Acquire);
        if id == 0 {
            None
        } else {
            Some(id)
        }
    }

    fn is_wounded(&self) -> bool {
        self.wounded_by.load(Ordering::Acquire) != 0
    }

    /// Zero-lost-wakeup wait until this transaction is wounded.
    async fn wait_wounded(&self) -> u64 {
        loop {
            let fut = self.notify.notified();
            tokio::pin!(fut);
            fut.as_mut().enable();
            if let Some(by_txn) = self.wounded_by_opt() {
                return by_txn;
            }
            fut.await;
        }
    }
}

struct HolderEntry {
    priority: TxnPriority,
    mode: LockMode,
    wound: Arc<WoundState>,
}

struct WaiterEntry {
    priority: TxnPriority,
    mode: LockMode,
    wound: Arc<WoundState>,
    notify: Arc<Notify>,
}

#[derive(Default)]
struct LockSlot {
    holders: Vec<HolderEntry>,
    waiters: Vec<WaiterEntry>,
}

impl LockSlot {
    fn can_grant_immediately(&self, priority: TxnPriority, mode: LockMode) -> bool {
        let compatible_with_holders = self
            .holders
            .iter()
            .all(|h| h.priority.txn_id == priority.txn_id || mode.compatible_with(h.mode));
        if !compatible_with_holders {
            return false;
        }
        // Strict priority ordering: do not jump ahead of an older conflicting waiter.
        !self
            .waiters
            .iter()
            .any(|w| !w.wound.is_wounded() && w.priority < priority && !mode.compatible_with(w.mode))
    }

    /// Wound every conflicting holder younger than `priority`. Returns the
    /// number of newly wounded holders.
    fn wound_younger_holders(&self, priority: TxnPriority, mode: LockMode) -> u64 {
        let mut newly_wounded = 0;
        for h in &self.holders {
            if h.priority.txn_id != priority.txn_id
                && !mode.compatible_with(h.mode)
                && priority < h.priority
                && h.wound.mark_wounded(priority.txn_id)
            {
                newly_wounded += 1;
            }
        }
        newly_wounded
    }

    /// Grant locks to waiting transactions in strict priority order (oldest first).
    fn grant_compatible_waiters(&mut self, wound_counter: &AtomicU64) {
        let idx = 0;
        while idx < self.waiters.len() {
            if self.waiters[idx].wound.is_wounded() {
                self.waiters.remove(idx);
                continue;
            }
            let w_priority = self.waiters[idx].priority;
            let w_mode = self.waiters[idx].mode;
            let compatible = self
                .holders
                .iter()
                .all(|h| h.priority.txn_id == w_priority.txn_id || w_mode.compatible_with(h.mode));
            if compatible {
                let waiter = self.waiters.remove(idx);
                self.holders.push(HolderEntry {
                    priority: waiter.priority,
                    mode: waiter.mode,
                    wound: waiter.wound,
                });
                waiter.notify.notify_one();
                if w_mode == LockMode::Exclusive {
                    break;
                }
            } else {
                // If this waiting transaction is older than a current holder,
                // make sure that younger holder is wounded.
                let newly = self.wound_younger_holders(w_priority, w_mode);
                if newly > 0 {
                    wound_counter.fetch_add(newly, Ordering::Relaxed);
                }
                // Stop scanning so younger readers don't starve an older writer.
                break;
            }
        }
    }

    fn release_txn(&mut self, txn_id: u64, wound_counter: &AtomicU64) {
        let before = self.holders.len();
        self.holders.retain(|h| h.priority.txn_id != txn_id);
        self.waiters.retain(|w| w.priority.txn_id != txn_id);
        if self.holders.len() != before {
            self.grant_compatible_waiters(wound_counter);
        }
    }
}

/// Cancellation-safe drop guard for an in-flight waiter on a single [`LockSlot`].
struct WaiterCleanupGuard<'a> {
    slot: &'a Arc<Mutex<LockSlot>>,
    txn_id: u64,
    wound_counter: &'a AtomicU64,
    armed: bool,
}

impl Drop for WaiterCleanupGuard<'_> {
    fn drop(&mut self) {
        if self.armed {
            let mut s = self
                .slot
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            s.release_txn(self.txn_id, self.wound_counter);
        }
    }
}

/// RAII guard holding a transaction's pre-declared read/write lock set in
/// canonical order. Releases all locks in reverse order on [`Drop`].
pub struct LockGuardSet {
    manager: Arc<LockManager>,
    priority: TxnPriority,
    wound: Arc<WoundState>,
    keys: Vec<LockKey>,
    modes: Vec<LockMode>,
    slots: Vec<Arc<Mutex<LockSlot>>>,
    acquired_at: Instant,
}

impl LockGuardSet {
    pub fn keys(&self) -> &[LockKey] {
        &self.keys
    }

    pub fn mode_of(&self, key: &LockKey) -> Option<LockMode> {
        self.keys
            .binary_search(key)
            .ok()
            .map(|idx| self.modes[idx])
    }

    /// Proof-carrying check: verify that this transaction pre-declared at least
    /// a `Read` (`Shared` or `Exclusive`) lock on `key` and has not been wounded.
    pub fn verify_read(&self, key: &LockKey) -> Result<(), LockError> {
        self.check_wounded()?;
        debug_assert!(
            self.mode_of(key).is_some(),
            "LockGuardSet::verify_read failed: caller did not pre-declare Read/Write lock for {key:?}"
        );
        Ok(())
    }

    /// Proof-carrying check: verify that this transaction pre-declared a `Write`
    /// (`Exclusive`) lock on `key` and has not been wounded.
    pub fn verify_write(&self, key: &LockKey) -> Result<(), LockError> {
        self.check_wounded()?;
        debug_assert_eq!(
            self.mode_of(key),
            Some(LockMode::Exclusive),
            "LockGuardSet::verify_write failed: caller did not pre-declare Write lock for {key:?}"
        );
        Ok(())
    }

    pub fn txn_id(&self) -> u64 {
        self.priority.txn_id
    }

    pub fn priority(&self) -> TxnPriority {
        self.priority
    }

    pub fn held_duration(&self) -> Duration {
        self.acquired_at.elapsed()
    }

    /// Returns `true` if an older, higher-priority transaction has wounded this
    /// transaction and requested that it abort and retry.
    pub fn is_wounded(&self) -> bool {
        self.wound.is_wounded()
    }

    /// Returns `Err(LockError::Wounded { .. })` if wounded; call before
    /// committing state mutations or side effects.
    pub fn check_wounded(&self) -> Result<(), LockError> {
        match self.wound.wounded_by_opt() {
            Some(by_txn) => Err(LockError::Wounded { by_txn }),
            None => Ok(()),
        }
    }

    /// Resolves with the wounding transaction's ID as soon as an older
    /// transaction wounds this guard (ideal for `tokio::select!`).
    pub async fn wounded(&self) -> u64 {
        self.wound.wait_wounded().await
    }
}

impl Drop for LockGuardSet {
    fn drop(&mut self) {
        // Release in reverse canonical order.
        while let Some(slot) = self.slots.pop() {
            let mut s = slot
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            s.release_txn(self.priority.txn_id, &self.manager.total_wounds);
        }
        let held_us = self.acquired_at.elapsed().as_micros() as u64;
        update_max(&self.manager.peak_hold_us, held_us);
        self.manager.active_sets.fetch_sub(1, Ordering::Relaxed);
        if held_us >= LONG_HOLD_WARN_MS * 1_000 {
            tracing::warn!(
                txn_id = self.priority.txn_id,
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
    pub total_wounds: u64,
    pub total_retries: u64,
    pub table_entries: usize,
    pub peak_wait_us: u64,
    pub peak_hold_us: u64,
}

/// Concurrent, deadlock-free database-style Lock Manager with Conservative 2PL
/// pre-declared lock plans and timestamp-based Wound-Wait priority preemption.
pub struct LockManager {
    table: Mutex<HashMap<LockKey, Weak<Mutex<LockSlot>>>>,
    next_txn_id: AtomicU64,
    next_ts: AtomicU64,
    active_sets: AtomicU64,
    total_acquires: AtomicU64,
    total_wounds: AtomicU64,
    total_retries: AtomicU64,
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
            next_txn_id: AtomicU64::new(1),
            next_ts: AtomicU64::new(1),
            active_sets: AtomicU64::new(0),
            total_acquires: AtomicU64::new(0),
            total_wounds: AtomicU64::new(0),
            total_retries: AtomicU64::new(0),
            peak_wait_us: AtomicU64::new(0),
            peak_hold_us: AtomicU64::new(0),
        }
    }

    /// Mint a fresh monotonic [`TxnPriority`]. Earlier calls get smaller `ts`
    /// (higher priority). Preserve this value across retries so wounded
    /// transactions never starve.
    pub fn new_txn_priority(&self) -> TxnPriority {
        let ts = self.next_ts.fetch_add(1, Ordering::AcqRel);
        let txn_id = self.next_txn_id.fetch_add(1, Ordering::AcqRel);
        TxnPriority { ts, txn_id }
    }

    /// Mint a retry priority that preserves the transaction's original `ts`
    /// (keeping its age/priority) while assigning a fresh `txn_id` for clean
    /// waiter/holder tracking.
    pub fn retry_priority(&self, original: TxnPriority) -> TxnPriority {
        let txn_id = self.next_txn_id.fetch_add(1, Ordering::AcqRel);
        TxnPriority {
            ts: original.ts,
            txn_id,
        }
    }

    fn resolve_slots(
        &self,
        request: &LockRequest,
    ) -> Vec<(LockKey, LockMode, Arc<Mutex<LockSlot>>)> {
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
                let slot = table
                    .get(key)
                    .and_then(Weak::upgrade)
                    .unwrap_or_else(|| {
                        let fresh = Arc::new(Mutex::new(LockSlot::default()));
                        table.insert(key.clone(), Arc::downgrade(&fresh));
                        fresh
                    });
                (key.clone(), mode, slot)
            })
            .collect()
    }

    async fn acquire_single_slot(
        &self,
        slot: &Arc<Mutex<LockSlot>>,
        priority: TxnPriority,
        mode: LockMode,
        wound: &Arc<WoundState>,
    ) -> Result<(), LockError> {
        if let Some(by_txn) = wound.wounded_by_opt() {
            return Err(LockError::Wounded { by_txn });
        }

        let wait_notify = {
            let mut s = slot
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(by_txn) = wound.wounded_by_opt() {
                return Err(LockError::Wounded { by_txn });
            }
            if s.can_grant_immediately(priority, mode) {
                s.holders.push(HolderEntry {
                    priority,
                    mode,
                    wound: Arc::clone(wound),
                });
                return Ok(());
            }
            // Wound-Wait: if we are older than any conflicting holder, wound them.
            let newly = s.wound_younger_holders(priority, mode);
            if newly > 0 {
                self.total_wounds.fetch_add(newly, Ordering::Relaxed);
            }
            let notify = Arc::new(Notify::new());
            let pos = s
                .waiters
                .binary_search_by_key(&priority, |w| w.priority)
                .unwrap_or_else(|p| p);
            s.waiters.insert(
                pos,
                WaiterEntry {
                    priority,
                    mode,
                    wound: Arc::clone(wound),
                    notify: Arc::clone(&notify),
                },
            );
            notify
        };

        let mut cleanup = WaiterCleanupGuard {
            slot,
            txn_id: priority.txn_id,
            wound_counter: &self.total_wounds,
            armed: true,
        };

        loop {
            tokio::select! {
                biased;
                by_txn = wound.wait_wounded() => {
                    // `cleanup` releases us from waiters/holders on drop.
                    return Err(LockError::Wounded { by_txn });
                }
                _ = wait_notify.notified() => {
                    let s = slot
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    if s.holders.iter().any(|h| h.priority.txn_id == priority.txn_id) {
                        if let Some(by_txn) = wound.wounded_by_opt() {
                            drop(s);
                            return Err(LockError::Wounded { by_txn });
                        }
                        cleanup.armed = false;
                        return Ok(());
                    }
                }
            }
        }
    }

    /// Acquire every pre-declared lock in `request` in strict canonical
    /// [`LockKey`] order under the given [`TxnPriority`] using Wound-Wait.
    ///
    /// If wounded mid-acquisition, releases every lock already acquired and
    /// returns `Err(LockError::Wounded { by_txn })`.
    pub async fn acquire_txn(
        self: &Arc<Self>,
        priority: TxnPriority,
        request: LockRequest,
    ) -> Result<LockGuardSet, LockError> {
        let wait_started = Instant::now();
        let resolved = self.resolve_slots(&request);
        let wound = Arc::new(WoundState::new());
        let mut keys = Vec::with_capacity(resolved.len());
        let mut modes = Vec::with_capacity(resolved.len());
        let mut acquired_slots: Vec<Arc<Mutex<LockSlot>>> = Vec::with_capacity(resolved.len());

        for (key, mode, slot) in resolved {
            match self
                .acquire_single_slot(&slot, priority, mode, &wound)
                .await
            {
                Ok(()) => {
                    keys.push(key);
                    modes.push(mode);
                    acquired_slots.push(slot);
                }
                Err(err) => {
                    // Roll back every lock acquired so far in reverse order.
                    while let Some(held) = acquired_slots.pop() {
                        let mut s = held
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        s.release_txn(priority.txn_id, &self.total_wounds);
                    }
                    return Err(err);
                }
            }
        }

        let wait_us = wait_started.elapsed().as_micros() as u64;
        update_max(&self.peak_wait_us, wait_us);
        self.total_acquires.fetch_add(1, Ordering::Relaxed);
        self.active_sets.fetch_add(1, Ordering::Relaxed);
        Ok(LockGuardSet {
            manager: Arc::clone(self),
            priority,
            wound,
            keys,
            modes,
            slots: acquired_slots,
            acquired_at: Instant::now(),
        })
    }

    /// Acquire every lock in `request`, automatically retrying with preserved
    /// original timestamp if wounded during acquisition.
    pub async fn acquire(self: &Arc<Self>, request: LockRequest) -> LockGuardSet {
        let original = self.new_txn_priority();
        let mut current = original;
        loop {
            match self.acquire_txn(current, request.clone()).await {
                Ok(guard) => return guard,
                Err(LockError::Wounded { .. }) => {
                    self.total_retries.fetch_add(1, Ordering::Relaxed);
                    tokio::task::yield_now().await;
                    current = self.retry_priority(original);
                }
            }
        }
    }

    /// Full Conservative 2PL + Wound-Wait transaction driver:
    /// 1. Allocates a timestamp [`TxnPriority`] once (preserved across retries
    ///    so older transactions never starve).
    /// 2. Calls `plan_locks()` to pre-compute the complete Read/Write
    ///    [`LockPlan`] before acquiring any lock.
    /// 3. Acquires all locks in canonical order with Wound-Wait.
    /// 4. Runs `body(guard)`. If wounded either during acquisition or inside
    ///    `body`, drops all locks and retries with the original timestamp.
    pub async fn run_txn<PlanFn, BodyFn, Fut, T>(
        self: &Arc<Self>,
        mut plan_locks: PlanFn,
        mut body: BodyFn,
    ) -> T
    where
        PlanFn: FnMut() -> LockPlan,
        BodyFn: FnMut(LockGuardSet) -> Fut,
        Fut: std::future::Future<Output = Result<T, LockError>>,
    {
        let original = self.new_txn_priority();
        let mut current = original;
        loop {
            let plan = plan_locks();
            let guard = match self.acquire_txn(current, plan).await {
                Ok(g) => g,
                Err(LockError::Wounded { .. }) => {
                    self.total_retries.fetch_add(1, Ordering::Relaxed);
                    tokio::task::yield_now().await;
                    current = self.retry_priority(original);
                    continue;
                }
            };
            match body(guard).await {
                Ok(value) => return value,
                Err(LockError::Wounded { .. }) => {
                    self.total_retries.fetch_add(1, Ordering::Relaxed);
                    tokio::task::yield_now().await;
                    current = self.retry_priority(original);
                }
            }
        }
    }

    /// Non-blocking all-or-nothing acquisition in canonical order (does not
    /// wound existing holders).
    pub fn try_acquire(self: &Arc<Self>, request: LockRequest) -> Option<LockGuardSet> {
        let priority = self.new_txn_priority();
        let resolved = self.resolve_slots(&request);
        let wound = Arc::new(WoundState::new());
        let mut keys = Vec::with_capacity(resolved.len());
        let mut modes = Vec::with_capacity(resolved.len());
        let mut acquired_slots: Vec<Arc<Mutex<LockSlot>>> = Vec::with_capacity(resolved.len());

        for (key, mode, slot) in resolved {
            let granted = {
                let mut s = slot
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if s.can_grant_immediately(priority, mode) {
                    s.holders.push(HolderEntry {
                        priority,
                        mode,
                        wound: Arc::clone(&wound),
                    });
                    true
                } else {
                    false
                }
            };
            if granted {
                keys.push(key);
                modes.push(mode);
                acquired_slots.push(slot);
            } else {
                while let Some(held) = acquired_slots.pop() {
                    let mut s = held
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    s.release_txn(priority.txn_id, &self.total_wounds);
                }
                return None;
            }
        }

        self.total_acquires.fetch_add(1, Ordering::Relaxed);
        self.active_sets.fetch_add(1, Ordering::Relaxed);
        Some(LockGuardSet {
            manager: Arc::clone(self),
            priority,
            wound,
            keys,
            modes,
            slots: acquired_slots,
            acquired_at: Instant::now(),
        })
    }

    pub async fn acquire_shared(self: &Arc<Self>, key: LockKey) -> LockGuardSet {
        self.acquire(LockRequest::new().read(key)).await
    }

    pub async fn acquire_exclusive(self: &Arc<Self>, key: LockKey) -> LockGuardSet {
        self.acquire(LockRequest::new().write(key)).await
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
            total_wounds: self.total_wounds.load(Ordering::Relaxed),
            total_retries: self.total_retries.load(Ordering::Relaxed),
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
            .try_acquire(LockRequest::new().write(LockKey::Map("杭州城".into())))
            .is_none());
        let other = lm
            .try_acquire(LockRequest::new().write(LockKey::Map("花雨洞二层".into())))
            .expect("disjoint map lock must succeed immediately");
        drop(r1);
        drop(r2);
        drop(other);
        assert!(lm
            .try_acquire(LockRequest::new().write(LockKey::Map("杭州城".into())))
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
                    let req = if i % 2 == 0 {
                        LockPlan::new()
                            .write(LockKey::Player("高启强".into()))
                            .write(LockKey::Player("卡拉".into()))
                            .read(LockKey::Map("花雨洞二层".into()))
                    } else {
                        LockPlan::new()
                            .write(LockKey::Player("卡拉".into()))
                            .read(LockKey::Map("花雨洞二层".into()))
                            .write(LockKey::Player("高启强".into()))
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
        let req = LockPlan::new()
            .read(LockKey::Player("甲".into()))
            .write(LockKey::Player("甲".into()));
        assert_eq!(req.len(), 1);
        let guard = lm.acquire(req).await;
        assert!(lm
            .try_acquire(LockPlan::new().read(LockKey::Player("甲".into())))
            .is_none());
        drop(guard);
    }

    #[tokio::test]
    async fn older_txn_wounds_younger_holder_while_younger_waits_for_older() {
        let lm = Arc::new(LockManager::new());
        let older_p = lm.new_txn_priority();
        let younger_p = lm.new_txn_priority();
        assert!(older_p < younger_p);

        // 1. Younger holds Exclusive lock on Map("杭州城").
        let young_guard = lm
            .acquire_txn(
                younger_p,
                LockPlan::new().write(LockKey::Map("杭州城".into())),
            )
            .await
            .expect("younger acquires uncontended");
        assert!(!young_guard.is_wounded());

        // 2. Older requests Exclusive lock on the same map -> must WOUND younger!
        let lm_clone = Arc::clone(&lm);
        let older_task = tokio::spawn(async move {
            lm_clone
                .acquire_txn(older_p, LockPlan::new().write(LockKey::Map("杭州城".into())))
                .await
        });

        let wounded_by = tokio::time::timeout(Duration::from_millis(200), young_guard.wounded())
            .await
            .expect("older txn must wound younger holder promptly");
        assert_eq!(wounded_by, older_p.txn_id);
        assert!(young_guard.is_wounded());
        assert_eq!(
            young_guard.check_wounded(),
            Err(LockError::Wounded {
                by_txn: older_p.txn_id
            })
        );

        // Younger aborts and drops its guard -> older immediately acquires!
        drop(young_guard);
        let older_guard = tokio::time::timeout(Duration::from_millis(200), older_task)
            .await
            .expect("older must acquire once younger drops")
            .unwrap()
            .expect("older succeeds");
        assert!(!older_guard.is_wounded());

        // 3. Now an even younger txn requests the same map -> must WAIT (not wound older!).
        let newest_p = lm.new_txn_priority();
        let lm_clone2 = Arc::clone(&lm);
        let newest_task = tokio::spawn(async move {
            lm_clone2
                .acquire_txn(
                    newest_p,
                    LockPlan::new().write(LockKey::Map("杭州城".into())),
                )
                .await
        });
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert!(
            !older_guard.is_wounded(),
            "younger txn must WAIT and never wound an older holder"
        );
        drop(older_guard);
        let newest_guard = tokio::time::timeout(Duration::from_millis(200), newest_task)
            .await
            .expect("younger acquires once older finishes")
            .unwrap()
            .expect("younger succeeds");
        drop(newest_guard);
        assert!(lm.stats().total_wounds >= 1);
    }

    #[tokio::test]
    async fn run_txn_retries_wounded_transaction_preserving_original_timestamp() {
        let lm = Arc::new(LockManager::new());
        let older_p = lm.new_txn_priority();
        let attempts = Arc::new(AtomicUsize::new(0));
        let seen_ts = Arc::new(Mutex::new(Vec::<u64>::new()));

        let lm_young = Arc::clone(&lm);
        let attempts_c = Arc::clone(&attempts);
        let seen_ts_c = Arc::clone(&seen_ts);
        let started = Arc::new(Notify::new());
        let started_c = Arc::clone(&started);

        let young_task = tokio::spawn(async move {
            lm_young
                .run_txn(
                    || LockPlan::new().write(LockKey::Player("高启强".into())),
                    |guard| {
                        let attempts_c = Arc::clone(&attempts_c);
                        let seen_ts_c = Arc::clone(&seen_ts_c);
                        let started_c = Arc::clone(&started_c);
                        async move {
                            seen_ts_c.lock().unwrap().push(guard.priority().ts);
                            let n = attempts_c.fetch_add(1, Ordering::SeqCst);
                            if n == 0 {
                                started_c.notify_one();
                                // Wait to be wounded by the older transaction.
                                let by_txn = guard.wounded().await;
                                return Err(LockError::Wounded { by_txn });
                            }
                            guard.check_wounded()?;
                            Ok(42usize)
                        }
                    },
                )
                .await
        });

        started.notified().await;
        let older_guard = lm
            .acquire_txn(
                older_p,
                LockPlan::new().write(LockKey::Player("高启强".into())),
            )
            .await
            .expect("older wounds younger and acquires");
        drop(older_guard);

        let res = tokio::time::timeout(Duration::from_millis(500), young_task)
            .await
            .expect("wounded txn must retry and complete")
            .unwrap();
        assert_eq!(res, 42);
        assert_eq!(attempts.load(Ordering::SeqCst), 2);
        let timestamps = seen_ts.lock().unwrap();
        assert_eq!(timestamps.len(), 2);
        assert_eq!(
            timestamps[0], timestamps[1],
            "retrying transaction must preserve its original timestamp to prevent starvation"
        );
        assert!(lm.stats().total_retries >= 1);
    }

    #[tokio::test]
    async fn v3_and_read_only_world_handles_do_not_block_on_global_world_lease() {
        let world = crate::world::share(crate::world::World::new(
            std::collections::HashMap::new(),
            crate::skills::SkillCatalogue::default(),
            crate::passability::PassabilityMap::new(),
            Default::default(),
        ));
        // Warm the read-only data cache (happens once at server start).
        let _ = world.data().await;
        let _global_hold = world.lease().await;

        let result = tokio::time::timeout(Duration::from_millis(200), async {
            let _v3_guard = world
                .locks()
                .acquire(LockPlan::new().write(LockKey::V3Player("高启强".into())))
                .await;
            let now_ms = world.simulation_clock().unix_time_ms();
            let _items_count = world.data().await.items.len();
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

        let _map_a = world
            .locks()
            .acquire(LockPlan::new().write(LockKey::Map("武夷山秘道".into())))
            .await;

        tokio::time::timeout(Duration::from_millis(200), async {
            let _ = crate::world::ensure_map_populated_async(&world, "杭州城").await;
            let lease = world.lease().await;
            assert!(lease.maps.contains_key("杭州城"));
        })
        .await
        .expect("disjoint map population and world.lease() must not block on another map's lock");
    }

    #[tokio::test]
    async fn path_occupancy_and_populated_map_fast_path_never_block_on_global_world_lease() {
        let mut raw = crate::world::World::new(
            std::collections::HashMap::new(),
            crate::skills::SkillCatalogue::default(),
            crate::passability::PassabilityMap::new(),
            Default::default(),
        );
        let mut map = crate::world::MapInstance::new("杭州城".into());
        map.populated = true;
        raw.maps.insert("杭州城".into(), map);
        raw.online.insert(
            "高启强".into(),
            xlqy3_shared::models::PlayerState {
                name: "高启强".into(),
                map: "杭州城".into(),
                x: 640,
                y: 320,
                dead: false,
                move_running: false,
                ..Default::default()
            },
        );
        let world = crate::world::share(raw);

        // Hold the global world lease continuously!
        let _global_hold = world.lease().await;

        tokio::time::timeout(Duration::from_millis(200), async {
            // Fast path for already-populated map must not wait for world.lease().
            assert!(!crate::world::ensure_map_populated_async(&world, "杭州城").await);
            // Unmounted path occupancy reads from ShardedMapTable under Read(Map) without world.lease().
            let occ = crate::world::path_occupancy_async(&world, "杭州城", false).await;
            assert!(
                occ.contains_point(640, 320),
                "standing player cell must be reflected in ShardedMapTable occupancy"
            );
            // Mounted path occupancy is 0-lock and empty.
            let mounted_occ = crate::world::path_occupancy_async(&world, "杭州城", true).await;
            assert!(!mounted_occ.contains_point(640, 320));
        })
        .await
        .expect("ShardedMapTable fast paths must complete while global world.lease() is held");
    }

    #[tokio::test]
    async fn proof_carrying_lock_guard_rejects_wounded_reads() {
        let lm = Arc::new(LockManager::new());
        let older = lm.new_txn_priority();
        let younger = lm.new_txn_priority();

        let young_guard = lm
            .acquire_txn(younger, LockPlan::new().read(LockKey::Map("杭州城".into())))
            .await
            .unwrap();
        assert!(young_guard
            .verify_read(&LockKey::Map("杭州城".into()))
            .is_ok());

        let lm_c = Arc::clone(&lm);
        let older_task = tokio::spawn(async move {
            lm_c.acquire_txn(older, LockPlan::new().write(LockKey::Map("杭州城".into())))
                .await
        });

        let by_txn = tokio::time::timeout(Duration::from_millis(200), young_guard.wounded())
            .await
            .expect("older writer must wound younger reader");
        assert_eq!(by_txn, older.txn_id);
        assert_eq!(
            young_guard.verify_read(&LockKey::Map("杭州城".into())),
            Err(LockError::Wounded {
                by_txn: older.txn_id
            })
        );
        drop(young_guard);
        let older_guard = older_task.await.unwrap().unwrap();
        assert!(older_guard
            .verify_write(&LockKey::Map("杭州城".into()))
            .is_ok());
    }

    #[tokio::test]
    async fn cross_map_mailboxes_and_storage_writer_never_block_on_global_world_lease() {
        let raw = crate::world::World::new(
            std::collections::HashMap::new(),
            crate::skills::SkillCatalogue::default(),
            crate::passability::PassabilityMap::new(),
            Default::default(),
        );
        let world = crate::world::share(raw);
        let mut rx = world.mailboxes().messages.open_owned("高启强");

        // Hold global world.lease() continuously!
        let _global_hold = world.lease().await;

        tokio::time::timeout(Duration::from_millis(200), async {
            // Cross-map mailbox delivery works completely outside world.lease().
            let posted = world.mailboxes().messages.post(
                "高启强",
                xlqy3_shared::chat_channel::system_text("跨地图无锁邮箱测试"),
            );
            assert!(posted);
            let received = rx.recv().await.expect("mailbox message delivered");
            assert!(matches!(received, xlqy3_shared::models::S2cMsg::Chat { .. }));

            // Durable storage writer dispatch works completely outside world.lease().
            let value = world
                .storage_writer()
                .run(|| Ok::<usize, anyhow::Error>(77))
                .await
                .unwrap()
                .unwrap();
            assert_eq!(value, 77);
        })
        .await
        .expect("mailboxes and storage_writer must never block behind world.lease()");
    }
}
