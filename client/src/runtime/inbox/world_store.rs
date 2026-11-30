//! Authoritative typed world snapshot and its revision counters.

use std::sync::atomic::AtomicU64;
use std::sync::{LazyLock, Mutex};

use crate::ui;

/// Latest decoded typed action outcome, retained only for deterministic render
/// diagnostics. This is event state rather than durable WorldSnapshot state:
/// replacing the world must not replay an old attack, but E2E controllers need
/// to distinguish an accepted retry from a server rejection and its reason.
pub(crate) static LAST_ACTION_OUTCOME: LazyLock<Mutex<Option<xlqy_wire::ActionOutcome>>> =
    LazyLock::new(|| Mutex::new(None));
pub(crate) static LAST_ACTION_OUTCOME_SEQ: AtomicU64 = AtomicU64::new(0);
/// B4 fbs receive: the latest typed WorldSnapshot decoded from an initial/resync
/// fbs frame (with the cached catalogue's item_defs/skill_defs already merged in),
/// and then incrementally updated by typed S2C events. Runtime heartbeat frames
/// do not carry gameplay/UI state.
pub(crate) static FBS_WORLD: LazyLock<Mutex<Option<ui::WorldSnapshot>>> =
    LazyLock::new(|| Mutex::new(None));
/// Monotonic identity of full World frames. Incremental events mutate the
/// current projection without making an old spawn point a fresh resync.
pub(crate) static FBS_WORLD_REVISION: AtomicU64 = AtomicU64::new(0);
/// Position baselines are intentionally narrower than general world/UI
/// invalidation. Only a full selected-character snapshot or EnterMap may move
/// the owning player's local prediction cursor.
pub(crate) static FBS_PLACEMENT_REVISION: AtomicU64 = AtomicU64::new(0);
pub(crate) type FbsCatalogue = (
    Vec<ui::ItemDef>,
    Vec<ui::SkillDef>,
    std::collections::HashMap<String, ui::Sprite>,
    Vec<ui::QueryRow>,
    Vec<ui::CraftRecipeDef>,
);
pub(crate) static FBS_CATALOGUE: LazyLock<Mutex<Option<FbsCatalogue>>> =
    LazyLock::new(|| Mutex::new(None));

/// Keep the latest `S2cCatalogue`. An in-game language switch re-sends it
/// (`C2sSetLocale`): the current world takes the new item and skill
/// descriptions at once instead of at the next full World frame.
pub(crate) fn install_catalogue(catalogue: FbsCatalogue) {
    if let Some(world) = FBS_WORLD.lock().unwrap().as_mut() {
        xlqy_wire::session_link::hydrate_from_catalogue(world, &catalogue);
        FBS_WORLD_REVISION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    *FBS_CATALOGUE.lock().unwrap() = Some(catalogue);
}
