//! Pure server-hosted assistant reducer.
//!
//! This module deliberately has no socket, storage, Bevy, or world-lock access.
//! The session adapter supplies typed observations and executes returned intents
//! only after revalidating `run_id` and `revision` in the character action arbiter.

pub(crate) mod auto_open;
mod capture;
mod chat;
mod combat_driver;
mod combat_progress;
mod companions;
#[cfg(test)]
mod decision_clock;
pub(crate) mod default_attack;
mod diagnostics;
mod efficiency;
pub(crate) mod escape;
pub(crate) mod filters;
mod fruitless_fights;
mod ignored_walks;
pub(crate) mod item_use;
mod lost_targets;
mod main_loop;
pub(crate) mod maintenance;
pub(crate) mod medicine;
pub(crate) mod meditation;
mod pickup;
mod profile;
pub(crate) mod protection;
mod recent_receipts;
mod reminder;
mod resource_competition;
mod resource_observation;
mod roaming;
mod runtimes;
pub(crate) use runtimes::{current_epoch, AssistantRuntimes};
pub(crate) mod sight;
mod skill_selection;
mod slot_timers;
mod source_npcs;
mod statistics;
mod unreachable_targets;
pub(crate) mod walks;
use combat_driver::source_distance_in_range;
pub(crate) use combat_driver::CombatPreparation;
pub(crate) use companions::{CompanionRelease, CompanionTarget};
#[cfg(test)]
use decision_clock::DecisionClock;
pub(crate) use profile::migrate_profile;
use slot_timers::{SlotTimers, TimerIndex};

use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Duration;

use crate::world::route_planning::{NextRoute, RouteQuestion};

use xlqy3_shared::models::{
    AssistantAmount, AssistantControlResultKind, AssistantNamedCount, AssistantProfile,
    AssistantRuntimePhase, AssistantRuntimeStopReason, AssistantStatistics, C2sMsg, S2cMsg,
    StoredAssistantActivityKind, StoredAssistantBossPolicy, StoredAssistantConfig,
    ASSISTANT_CONFIG_SCHEMA_VERSION,
};


mod control;
mod navigation;
mod observation;
mod runtime;
mod target_selection;
mod types;

#[cfg(test)]
pub use control::StartError;
use control::{phase_to_model, statistics_to_model};
pub use control::{
    handle_control_command, is_manual_override_command, manual_override, snapshot, state_changed,
};
#[cfg(test)]
pub(crate) use navigation::{plan_navigation, plan_roam_navigation};
pub(crate) use navigation::{
    advance_navigation, build_entity_navigation, build_roam_navigation,
    resolve_entity_navigation_target, sample_roam_navigation_destination,
};
pub use navigation::{motion_replanned, motion_stopped};
pub(crate) use observation::observe_world;
pub use observation::WorldObservation;
#[cfg(test)]
use target_selection::source_resource_in_range;
use target_selection::{
    elliptical_distance_sq, percent, source_escape_allows_attack, source_resource_attempt_limit,
    within_rect,
};
use types::CombatRunSnapshot;
pub use types::{
    ActivityConfig, ActivityKind, BossPolicy, Config, ConfigError, Intent, NavigationAdvance,
    NavigationExecution, NavigationReplan, Phase, PlayerObservation, Runtime, SkillObservation,
    SkillSlot, Statistics, StopReason, TargetCapability, TargetFilter, TargetLease,
    TargetObservation, TargetPreference,
};

#[cfg(test)]
mod auto_open_treasure_tests;
#[cfg(test)]
mod tests;
