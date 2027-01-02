//! skills.rs — Skill catalogue and skill-use logic.
//!
//! Loads skill definitions from the offline-compiled FlatBuffers catalogue.
//! Provides `learn_skill`, `use_skill`, and passive skill application.

use anyhow::{bail, Context};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::Duration;
use xlqy3_shared::models::{PlayerState, SkillEntry};
use xlqy3_shared::proto::wrapper::xlqy3::proto as p;

pub const SOURCE_MAGIC_CASTS_PER_SECOND: u8 = 2;
pub const SOURCE_MAGIC_TARGET_X: u16 = 400;
pub const SOURCE_MAGIC_TARGET_Y: u16 = 300;
pub const SOURCE_MAGIC_DEST_X: u16 = 260;
pub const SOURCE_MAGIC_DEST_Y: u16 = 160;
pub const SOURCE_TELEPORT_X: u16 = 640;
pub const SOURCE_TELEPORT_Y: u16 = 480;
pub const SOURCE_LOCK_REGION_DISTANCE: u32 = 128;
const SOURCE_MAGIC_FRAMES_PER_SECOND: u64 = 25;
const SOURCE_DEFAULT_PROJECTILE_FRAMES: u64 = 75;
pub(crate) const SOURCE_ALL_GEOMETRY_PHASES: u16 = u16::MAX;

// ── Skill template ──────────────────────────────────────────────────────────


mod catalogue;
mod effective_reach;
mod geometry;
mod model;
mod release_schedule;

#[cfg(test)]
use catalogue::is_player_learnable_template;
pub(crate) use catalogue::{
    free_life_skill_rank, paid_source_rank, restore_life_point_allowance,
    source_profession_matches, FREE_GATHERING_RANK,
};
pub use catalogue::{
    assign_quick_skill, clear_quick_skill, learn_skill, refresh_source_total_points,
    upgrade_skill, SkillCatalogue,
};
pub(crate) use effective_reach::source_skill_effective_reach;
#[cfg(test)]
use geometry::{
    source_area_rect_contains, source_projectile_position, source_projectile_step_vector,
    source_random_region_centers,
};
#[cfg(test)]
pub(crate) use geometry::{
    source_movement_contains, source_projectile_step_contains, source_projectile_step_startpoint,
};
pub(crate) use geometry::{
    first_hit_sample, source_blow_point, source_movement_phase_center,
    source_movement_phase_contains, source_projectile_step_endpoint,
    source_projectile_step_first_point_where, source_projectile_step_hit_point,
};
#[cfg(test)]
pub(crate) use model::consume_source_cast_resources;
pub(crate) use model::{
    consume_source_cast_resources_with_maxima, npc_magic_runtime_level, runtime_level_for_entry,
    source_cast_resources_available, source_cast_shortage, source_skill_function, CastShortage,
    SourceSkillFunction,
};
#[cfg(test)]
pub use model::{SkillAttack, SkillCosts, SkillStatBonus, SkillTiming, SkillUnlock};
pub use model::{SkillAnimationTiming, SkillLevel, SkillOutcomeSemantic, SkillSemantic, SkillTemplate};
#[cfg(test)]
use release_schedule::source_magic_frame_delay;
#[cfg(test)]
pub(crate) use release_schedule::{source_projectile_delay, SourceImpactScheduleEntry};
pub(crate) use release_schedule::{
    source_impact_schedule, source_is_projectile, source_lock_region_in_range,
    source_magic_destination_contains, source_magic_target_in_range, source_teleport_in_range,
    source_visual_release_objects,
};

#[cfg(test)]
mod proficiency_tests;
#[cfg(test)]
mod tests;
