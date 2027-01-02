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

#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct SkillAnimationTiming {
    #[serde(default)]
    pub cast_time: String,
    #[serde(default)]
    pub fly_time: String,
    #[serde(default)]
    #[allow(dead_code)] // source-schema mirror, kept for export/diff audits
    pub explode_time: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct SkillOutcomeSemantic {
    pub kind: p::SkillOutcomeKindStorage,
    pub channel: p::SkillOutcomeChannelStorage,
    pub operation: p::SkillOutcomeOperationStorage,
    pub lifecycle: p::SkillOutcomeLifecycleStorage,
    pub value_source: p::SkillValueSourceStorage,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SkillSemantic {
    pub activation: p::SkillActivationStorage,
    pub function: p::SkillFunctionStorage,
    pub target: p::SkillTargetStorage,
    pub delivery: p::SkillDeliveryStorage,
    pub outcomes: Vec<SkillOutcomeSemantic>,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct SkillTemplate {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub profession: String,
    #[serde(default)]
    pub school: String,
    #[serde(default)]
    pub func: String, // exact source function id; 1=enhance, 2=recover, 3=attack
    #[serde(default)]
    pub func_name: String, // "ATTACK", "HEAL", "DEBUFF", "PASSIVE_BUFF", etc.
    #[serde(default)]
    pub kind: i32, // exact source `m_Kind` from Init/法术系别
    #[serde(default)]
    pub target: String, // source semantic label derived from `m_ObjKind`
    #[serde(default)]
    pub target_code: String, // exact source `m_ObjKind`; blank and 0 differ
    #[serde(default)]
    pub wu_xing: String, // "NONE","METAL","WOOD","WATER","FIRE","EARTH"
    #[serde(default)]
    pub req_profession: String,
    #[serde(default)]
    pub max_level: u8,
    #[serde(default)]
    pub damage_cap: i32,
    #[serde(default)]
    pub damage_hits: i32,
    #[serde(default)]
    pub attack_range: i32,
    #[serde(default)]
    pub move_code: i32,
    #[serde(default)]
    pub move_type: String,
    #[serde(default)]
    pub direction: i32,
    #[serde(default)]
    pub position: i32,
    #[serde(default)]
    #[allow(dead_code)] // source-schema mirror, kept for export/diff audits
    pub follow: i32,
    #[serde(default)]
    #[allow(dead_code)] // source-schema mirror, kept for export/diff audits
    pub cast_action: i32,
    #[serde(default)]
    pub appendable: i32, // exact source `m_CanAppend`
    #[serde(default)]
    pub unlock: SkillUnlock,
    /// Exact `[Init]` runtime row. Life and catch skills deliberately keep
    /// loading this row at every level in the selected client/server.
    #[serde(default)]
    pub runtime_base: SkillLevel,
    #[serde(default)]
    pub levels: Vec<SkillLevel>,
    #[serde(default)]
    pub anim_timing: SkillAnimationTiming,
    /// Offline-compiled typed plan. Legacy strings stay temporarily for
    /// parity diagnostics, but new execution layers must consume this plan.
    #[serde(skip)]
    pub semantic: SkillSemantic,
}

/// Authoritative runtime route for the selected client's `m_Function` value.
///
/// Keep this mapping centralized: catalogue rows that do not classify here
/// must never fall through the cast path and consume resources as a no-op.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum SourceSkillFunction {
    Passive,
    Enhance,
    Recover,
    Attack,
    Rebound,
    Immunity,
    Lower,
    Relive,
    Turn,
    Append,
    Summon,
    Catch,
    Life,
}

impl SourceSkillFunction {
    pub(crate) fn is_offensive(self) -> bool {
        matches!(self, Self::Attack | Self::Lower | Self::Catch)
    }

    pub(crate) fn active_cast_rejection(self) -> Option<&'static str> {
        match self {
            Self::Passive => Some("passive-skill-not-castable"),
            Self::Life => Some("life-skill-requires-operation"),
            _ => None,
        }
    }
}

pub(crate) fn source_skill_function(template: &SkillTemplate) -> Option<SourceSkillFunction> {
    Some(match template.func.as_str() {
        "0" => SourceSkillFunction::Passive,
        "1" => SourceSkillFunction::Enhance,
        "2" => SourceSkillFunction::Recover,
        "3" => SourceSkillFunction::Attack,
        "4" => SourceSkillFunction::Rebound,
        "5" => SourceSkillFunction::Immunity,
        "6" => SourceSkillFunction::Lower,
        "7" => SourceSkillFunction::Relive,
        "8" => SourceSkillFunction::Turn,
        "9" => SourceSkillFunction::Append,
        "18" => SourceSkillFunction::Summon,
        "19" => SourceSkillFunction::Catch,
        "20" => SourceSkillFunction::Life,
        _ => return None,
    })
}

fn semantic_function(function: SourceSkillFunction) -> p::SkillFunctionStorage {
    match function {
        SourceSkillFunction::Passive => p::SkillFunctionStorage::Basic,
        SourceSkillFunction::Enhance => p::SkillFunctionStorage::Enhance,
        SourceSkillFunction::Recover => p::SkillFunctionStorage::Recover,
        SourceSkillFunction::Attack => p::SkillFunctionStorage::Attack,
        SourceSkillFunction::Rebound => p::SkillFunctionStorage::Rebound,
        SourceSkillFunction::Immunity => p::SkillFunctionStorage::Immunity,
        SourceSkillFunction::Lower => p::SkillFunctionStorage::Lower,
        SourceSkillFunction::Relive => p::SkillFunctionStorage::Relive,
        SourceSkillFunction::Turn => p::SkillFunctionStorage::Turn,
        SourceSkillFunction::Append => p::SkillFunctionStorage::Append,
        SourceSkillFunction::Summon => p::SkillFunctionStorage::Summon,
        SourceSkillFunction::Catch => p::SkillFunctionStorage::Catch,
        SourceSkillFunction::Life => p::SkillFunctionStorage::Live,
    }
}

fn validate_player_semantic(template: &SkillTemplate) -> anyhow::Result<()> {
    let function = source_skill_function(template)
        .with_context(|| format!("player skill {} has no source function", template.id))?;
    let expected_activation = match function {
        SourceSkillFunction::Passive => p::SkillActivationStorage::Passive,
        SourceSkillFunction::Life => p::SkillActivationStorage::LifeOperation,
        _ => p::SkillActivationStorage::Active,
    };
    let expected_target = match template.target.as_str() {
        "SELF_OR_CASTER_AREA" => p::SkillTargetStorage::SelfOrCasterArea,
        "ENTITY" => p::SkillTargetStorage::Entity,
        "POINT_OR_AREA" => p::SkillTargetStorage::PointOrArea,
        value => bail!("player skill {} has unknown target {value}", template.id),
    };
    let expected_delivery = match template.move_type.as_str() {
        "OWNER" => p::SkillDeliveryStorage::Owner,
        "SINGLE_TRACE" => p::SkillDeliveryStorage::SingleTrace,
        "MULTI_TRACE" => p::SkillDeliveryStorage::MultiTrace,
        "SINGLE_LOCK" => p::SkillDeliveryStorage::SingleLock,
        "MELEE_LOCK_REGION" => p::SkillDeliveryStorage::MeleeLockRegion,
        "FIXED_REGION" => p::SkillDeliveryStorage::FixedRegion,
        "OWNER_REGION_EIGHT_DIRECTION" => p::SkillDeliveryStorage::OwnerRegionEightDirection,
        "SINGLE_SECTOR_REGION_EIGHT_DIRECTION" => {
            p::SkillDeliveryStorage::SingleSectorRegionEightDirection
        }
        "RANDOM_MULTI_VERTICAL_FALL_REGION" => {
            p::SkillDeliveryStorage::RandomMultiVerticalFallRegion
        }
        "RANDOM_MULTI_SLOPE_FALL_REGION" => p::SkillDeliveryStorage::RandomMultiSlopeFallRegion,
        "DELAYED_RANDOM_MULTI_REGION" => p::SkillDeliveryStorage::DelayedRandomMultiRegion,
        "DELAYED_MULTI_LINE_REGION" => p::SkillDeliveryStorage::DelayedMultiLineRegion,
        "DELAYED_MULTI_SECTOR_REGION" => p::SkillDeliveryStorage::DelayedMultiSectorRegion,
        "DELAYED_PERSISTENT_WALL_REGION" => p::SkillDeliveryStorage::DelayedPersistentWallRegion,
        "LOCK_VERTICAL_FALL" => p::SkillDeliveryStorage::LockVerticalFall,
        "CIRCLE_FLY" => p::SkillDeliveryStorage::CircleFly,
        value => bail!("player skill {} has unknown delivery {value}", template.id),
    };
    if template.semantic.activation != expected_activation
        || template.semantic.function != semantic_function(function)
        || template.semantic.target != expected_target
        || template.semantic.delivery != expected_delivery
    {
        bail!(
            "player skill {} typed semantic header disagrees with its source declaration",
            template.id
        );
    }
    if template.semantic.outcomes.is_empty() {
        bail!("player skill {} has no typed outcomes", template.id);
    }
    if template
        .semantic
        .outcomes
        .iter()
        .any(|outcome| outcome.kind == p::SkillOutcomeKindStorage::Unspecified)
    {
        bail!(
            "player skill {} has an unspecified typed outcome",
            template.id
        );
    }
    Ok(())
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct SkillUnlock {
    #[serde(default)]
    pub req_level: u8,
    /// Source `需要点数`: minimum points already invested in this school.
    /// The selected game spends exactly one point per successful upgrade.
    #[serde(default)]
    pub fight_point_cost: i32,
    #[serde(default)]
    pub req_numen: i32,
    #[serde(default)]
    pub req_skill: String,
    #[serde(default)]
    pub req_skill_level: u8,
    #[serde(default)]
    #[allow(dead_code)] // source-schema mirror, kept for export/diff audits
    pub req_item: String,
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct SkillLevel {
    #[serde(default)]
    pub req_level: u8,
    /// Source `需要点数`: a school-total prerequisite, not an upgrade cost.
    #[serde(default)]
    pub fight_point_cost: i32,
    #[serde(default)]
    pub req_numen: i32,
    #[serde(default)]
    pub req_skill: String,
    #[serde(default)]
    pub req_skill_level: u8,
    /// Source cast-item prerequisite. It is retained here but the Windows
    /// AddPoint/AddLivePoint path does not consume or require it.
    #[serde(default)]
    pub req_item: String,
    /// Exact per-level `KsSkill::m_Percent` mode switch.
    #[serde(default)]
    pub percent: i32,
    /// Exact per-level `KsSkill::m_WuXing` value. A zero value is retained;
    /// unlike map NPC templates, player summons do not randomize it.
    #[serde(default)]
    pub wu_xing_code: i32,
    /// Exact per-level `KsSkill::m_Summon` character-table index.
    #[serde(default)]
    pub summon: u16,
    /// Exact per-level `KsSkill::m_CanAppend` value. The template field is
    /// retained for catalogue diagnostics; runtime combat uses this row.
    #[serde(default)]
    #[allow(dead_code)] // source-schema mirror, kept for export/diff audits
    pub appendable: i32,
    #[serde(default)]
    pub costs: SkillCosts,
    #[serde(default)]
    pub attack: Option<SkillAttack>,
    #[serde(default)]
    pub defend: Option<SkillAttack>,
    #[serde(default)]
    pub stat_bonus: SkillStatBonus,
    #[serde(default)]
    pub timing: SkillTiming,
    #[serde(default)]
    pub effects: HashMap<String, i32>,
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct SkillCosts {
    #[serde(default)]
    pub mana: i32,
    #[serde(default)]
    pub thew: i32,
    #[serde(default)]
    pub life: i32,
    #[serde(default)]
    pub dander: i32,
    #[serde(default)]
    pub numen: i32,
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct SkillAttack {
    #[serde(default)]
    pub phys: i32,
    #[serde(default)]
    pub magic: i32,
    #[serde(default)]
    pub fire: i32,
    #[serde(default)]
    pub lightning: i32,
    #[serde(default)]
    pub ice: i32,
    #[serde(default)]
    pub poison: i32,
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct SkillStatBonus {
    #[serde(default)]
    pub bonus_life: i32,
    #[serde(default)]
    pub bonus_thew: i32,
    #[serde(default)]
    pub bonus_mana: i32,
    #[serde(default)]
    pub bonus_accuracy: i32,
    #[serde(default)]
    pub bonus_dodge: i32,
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct SkillTiming {
    #[serde(default)]
    pub cooldown: u16,
    #[serde(default)]
    pub duration: u16,
    #[serde(default)]
    pub cast_delay: u16,
    #[serde(default)]
    pub aoe_range: i32,
    #[serde(default)]
    pub max_distance: i32,
    #[serde(default)]
    pub projectile_speed: i32,
    #[serde(default)]
    pub is_ultimate: i32,
}

pub(crate) fn runtime_level_for_entry(
    template: &SkillTemplate,
    entry: &SkillEntry,
) -> Option<SkillLevel> {
    if matches!(template.func.as_str(), "19" | "20") {
        // `KmSkill::LoadFile` deliberately keeps the section name at Init
        // for catch and life skills, regardless of their learned level.
        Some(template.runtime_base.clone())
    } else if entry.level == 0 {
        None
    } else {
        template.levels.get(usize::from(entry.level - 1)).cloned()
    }
}

/// `KsSkill::LoadFile` as used by `DelSpcHurt` for monster magic
/// (GameMain.cpp:19231-19232, KsSkill.cpp:64-68): `m_Level` is the NPC's
/// 法术等级; section `[m_Level]` is read only when `0 <= m_Level <= 等级上限`,
/// otherwise every level field comes from `[Init]`. Level 0 is the `[0]`
/// section (no attack values), not `[1]`.
pub(crate) fn npc_magic_runtime_level(template: &SkillTemplate, magic_level: u8) -> SkillLevel {
    if matches!(template.func.as_str(), "19" | "20") || magic_level > template.max_level {
        template.runtime_base.clone()
    } else if magic_level == 0 {
        SkillLevel::default()
    } else {
        template
            .levels
            .get(usize::from(magic_level - 1))
            .cloned()
            .unwrap_or_default()
    }
}

/// Selected client `KmObj::GetDistance`: vertical map units count twice.
pub(crate) fn source_target_distance(dx: u16, dy: u16) -> u32 {
    let dx = u64::from(dx);
    let dy = u64::from(dy);
    ((dx * dx + 4 * dy * dy) as f64).sqrt() as u32
}

pub(crate) fn source_lock_region_in_range(
    actor_x: u16,
    actor_y: u16,
    target_x: u16,
    target_y: u16,
) -> bool {
    source_target_distance(actor_x.abs_diff(target_x), actor_y.abs_diff(target_y))
        <= SOURCE_LOCK_REGION_DISTANCE
}

pub(crate) fn source_magic_target_in_range(
    actor_x: u16,
    actor_y: u16,
    target_x: u16,
    target_y: u16,
) -> bool {
    actor_x.abs_diff(target_x) <= SOURCE_MAGIC_TARGET_X
        && actor_y.abs_diff(target_y) <= SOURCE_MAGIC_TARGET_Y
}

pub(crate) fn source_magic_destination_contains(
    dest_x: u16,
    dest_y: u16,
    target_x: u16,
    target_y: u16,
) -> bool {
    dest_x.abs_diff(target_x) <= SOURCE_MAGIC_DEST_X
        && dest_y.abs_diff(target_y) <= SOURCE_MAGIC_DEST_Y
}

pub(crate) fn source_teleport_in_range(
    actor_x: u16,
    actor_y: u16,
    target_x: u16,
    target_y: u16,
) -> bool {
    actor_x.abs_diff(target_x) <= SOURCE_TELEPORT_X
        && actor_y.abs_diff(target_y) <= SOURCE_TELEPORT_Y
}

pub(crate) fn source_is_projectile(move_code: i32) -> bool {
    matches!(move_code, 1..=5 | 8 | 10 | 11)
}

/// Convert selected-client projectile units/frame to a server deadline.
///
/// `KmMagic::OnMove` advances once per 40 ms frame and deletes at
/// `距离/速度`, or after 75 frames when no distance is configured.
pub(crate) fn source_projectile_delay(
    level: &SkillLevel,
    actor_x: u16,
    actor_y: u16,
    target_x: u16,
    target_y: u16,
) -> Duration {
    let speed = level.timing.projectile_speed.max(1) as u64;
    let configured_frames = if level.timing.max_distance > 0 {
        u64::try_from(level.timing.max_distance)
            .unwrap_or(u64::MAX)
            .div_ceil(speed)
    } else {
        SOURCE_DEFAULT_PROJECTILE_FRAMES
    };
    let dx = u64::from(actor_x.abs_diff(target_x));
    let dy = u64::from(actor_y.abs_diff(target_y));
    let target_distance = ((dx * dx + dy * dy) as f64).sqrt().ceil() as u64;
    let target_frames = target_distance.div_ceil(speed).max(1);
    let frames = target_frames.min(configured_frames).max(1);
    Duration::from_millis(frames.saturating_mul(1_000) / SOURCE_MAGIC_FRAMES_PER_SECOND)
}

fn source_magic_frame_delay(frames: u64) -> Duration {
    Duration::from_millis(frames.saturating_mul(1_000) / SOURCE_MAGIC_FRAMES_PER_SECOND)
}

fn source_projectile_max_frames(level: &SkillLevel) -> u64 {
    let speed = u64::try_from(level.timing.projectile_speed.max(1)).unwrap_or(1);
    if level.timing.max_distance > 0 {
        u64::try_from(level.timing.max_distance).unwrap_or(u64::MAX) / speed
    } else {
        SOURCE_DEFAULT_PROJECTILE_FRAMES
    }
    .max(1)
}

fn source_fall_frames(level: &SkillLevel) -> u64 {
    350u64.div_ceil(u64::try_from(level.timing.projectile_speed.max(1)).unwrap_or(1))
}

/// One client-visible source magic object created when a cast is released.
///
/// The selected client represents falling objects with a 350 px screen-space
/// height. Random region falls create six objects, staggered by five 25 Hz
/// frames, and each object shares its phase with the authoritative impact
/// schedule used for damage and retirement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SourceVisualReleaseObject {
    pub geometry_phase: u16,
    pub origin_x: u16,
    pub origin_y: u16,
    pub destination_x: u16,
    pub destination_y: u16,
    pub launch_delay: Duration,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn source_visual_release_objects(
    move_code: i32,
    actor_x: u16,
    actor_y: u16,
    destination_x: u16,
    destination_y: u16,
    direction: u8,
    geometry_seed: u64,
) -> Vec<SourceVisualReleaseObject> {
    // KmMagicList::OnFlyParallelLine (7), OnFlySector (8), OnFlyCircle (32)
    // and OnFlyDelayLine (3) build one flying object per ray; each needs its
    // own release so the client draws every ray, not only phase 0.
    let object_count = match move_code {
        2 => 7,
        3 => 8,
        4 => 32,
        5 | 11 => 3,
        20 | 21 => 6,
        _ => 1,
    };
    // OnFlyParallelLine offsets each origin sideways from the cast ray.
    let parallel_offset = |geometry_phase: u16| {
        let (ray_x, ray_y) =
            source_direction_vector(actor_x, actor_y, destination_x, destination_y);
        let offset = i32::from(geometry_phase.min(6)) - 3;
        (offset * 32 * ray_y / 1024, -offset * 16 * ray_x / 1024)
    };
    let shifted = |x: u16, y: u16, (dx, dy): (i32, i32)| {
        let clamp = |value: i32| value.clamp(0, i32::from(u16::MAX)) as u16;
        (clamp(i32::from(x) + dx), clamp(i32::from(y) + dy))
    };
    (0..object_count)
        .map(|geometry_phase| {
            if move_code == 2 {
                let offset = parallel_offset(geometry_phase);
                let (origin_x, origin_y) = shifted(actor_x, actor_y, offset);
                let (destination_x, destination_y) = shifted(destination_x, destination_y, offset);
                return SourceVisualReleaseObject {
                    geometry_phase,
                    origin_x,
                    origin_y,
                    destination_x,
                    destination_y,
                    launch_delay: Duration::ZERO,
                };
            }
            let (landing_x, landing_y) = source_movement_phase_center(
                move_code,
                geometry_phase,
                actor_x,
                actor_y,
                destination_x,
                destination_y,
                direction,
                geometry_seed,
            );
            let (origin_x, origin_y) = match move_code {
                14 | 20 => (landing_x, landing_y.saturating_sub(350)),
                15 | 21 => (landing_x.saturating_add(350), landing_y.saturating_sub(350)),
                _ => (actor_x, actor_y),
            };
            SourceVisualReleaseObject {
                geometry_phase,
                origin_x,
                origin_y,
                destination_x: landing_x,
                destination_y: landing_y,
                launch_delay: match move_code {
                    11 | 20 | 21 => source_magic_frame_delay(u64::from(geometry_phase) * 5),
                    // OnFlyDelayLine: `m_Delay = i * 10`.
                    5 => source_magic_frame_delay(u64::from(geometry_phase) * 10),
                    _ => Duration::ZERO,
                },
            }
        })
        .collect()
}

/// Expand one released selected-client movement pattern into server-owned
/// magic-object deadlines.
///
/// The phase values preserve `KmMagicList` construction order. Delays are
/// expressed in its 25 Hz activation frames: multi-trace/random uses five
/// frames, delayed lines/sectors use one, and firewalls pulse every thirteen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SourceImpactScheduleEntry {
    pub geometry_phase: u16,
    /// One-based activation number after this object's construction delay.
    pub geometry_step: u16,
    /// Inclusive/exclusive `CheckObst` distance multipliers. Both are zero for
    /// non-projectile one-shot geometry.
    pub projectile_begin: u16,
    pub projectile_end: u16,
    /// `KmObj::m_Timer` retained when this activation enters MAGIC_BLOW.
    pub timer_carry: u8,
    pub completes_object: bool,
    pub delay: Duration,
}

fn source_one_shot_impact(geometry_phase: u16, delay: Duration) -> SourceImpactScheduleEntry {
    SourceImpactScheduleEntry {
        geometry_phase,
        geometry_step: 0,
        projectile_begin: 0,
        projectile_end: 0,
        timer_carry: 0,
        completes_object: true,
        delay,
    }
}

fn source_animation_frame_ticks(value: &str) -> u64 {
    let interval = value.trim().parse::<i64>().unwrap_or(1);
    u64::try_from((interval + 2).max(1)).unwrap_or(1)
}

/// `KmMagic::OnMove` tests `CheckObst(2, 4)` while an object is sent off.
const FIRST_FLIGHT_SAMPLE: u16 = 2;

fn source_flight_impacts(
    object_count: u16,
    launch_stagger_frames: u64,
    maximum_action: u64,
    send_frame_ticks: u64,
    fly_frame_ticks: u64,
) -> Vec<SourceImpactScheduleEntry> {
    let last_action = maximum_action.max(4);
    let move_frames = last_action.saturating_sub(3);
    let object_frames = send_frame_ticks.saturating_add(move_frames);
    let mut schedule = Vec::with_capacity(
        usize::from(object_count)
            .saturating_mul(usize::try_from(object_frames).unwrap_or(usize::MAX)),
    );
    for geometry_phase in 0..object_count {
        let launch = u64::from(geometry_phase).saturating_mul(launch_stagger_frames);
        for send_step in 1..=send_frame_ticks {
            schedule.push(SourceImpactScheduleEntry {
                geometry_phase,
                geometry_step: u16::try_from(send_step).unwrap_or(u16::MAX),
                projectile_begin: FIRST_FLIGHT_SAMPLE,
                projectile_end: 4,
                timer_carry: u8::try_from(send_step.saturating_sub(1) % send_frame_ticks.max(1))
                    .unwrap_or(u8::MAX),
                completes_object: false,
                delay: source_magic_frame_delay(launch.saturating_add(send_step)),
            });
        }
        for action in 4..=last_action {
            let activation = send_frame_ticks.saturating_add(action.saturating_sub(3));
            schedule.push(SourceImpactScheduleEntry {
                geometry_phase,
                geometry_step: u16::try_from(activation).unwrap_or(u16::MAX),
                projectile_begin: u16::try_from(action).unwrap_or(u16::MAX),
                projectile_end: u16::try_from(action.saturating_add(1)).unwrap_or(u16::MAX),
                timer_carry: u8::try_from(action.saturating_sub(4) % fly_frame_ticks.max(1))
                    .unwrap_or(u8::MAX),
                completes_object: action == last_action,
                delay: source_magic_frame_delay(launch.saturating_add(activation)),
            });
        }
    }
    schedule
}

pub(crate) fn source_impact_schedule(
    move_code: i32,
    learned_level: u8,
    level: &SkillLevel,
    animation: &SkillAnimationTiming,
    actor_x: u16,
    actor_y: u16,
    target_x: u16,
    target_y: u16,
) -> Vec<SourceImpactScheduleEntry> {
    let target_flight = source_projectile_delay(level, actor_x, actor_y, target_x, target_y);
    let flight_frames = source_projectile_max_frames(level);
    let send_frame_ticks = source_animation_frame_ticks(&animation.cast_time);
    let fly_frame_ticks = source_animation_frame_ticks(&animation.fly_time);
    let fall = source_magic_frame_delay(source_fall_frames(level));
    match move_code {
        // The selected client collision-checks every flying object on every
        // 40 ms `KmMagic::OnMove` activation, so each ray hits (and blows)
        // exactly when it reaches its target. Waiting until full flight
        // lets a near target move away and makes a wall behind that target
        // incorrectly win, so retain each object/frame explicitly.
        2 => source_flight_impacts(7, 0, flight_frames, send_frame_ticks, fly_frame_ticks),
        3 => source_flight_impacts(8, 0, flight_frames, send_frame_ticks, fly_frame_ticks),
        4 => source_flight_impacts(32, 0, flight_frames, send_frame_ticks, fly_frame_ticks),
        // OnFlySingleLine (KmMagicList.cpp:208-229): one MAGIC_FLY object
        // aimed by InitMoveKind, stepped by the same OnMove/CheckObst frames,
        // which leave out the first `2 * 速度` px (but see `first_hit_sample`).
        1 => source_flight_impacts(1, 0, flight_frames, send_frame_ticks, fly_frame_ticks),
        // OnFlyDelayLine: three objects launched `m_Delay = i * 10` apart.
        5 => source_flight_impacts(3, 10, flight_frames, send_frame_ticks, fly_frame_ticks),
        // Tracking direction is recomputed from the fixed cast origin to the
        // target's current position at every flight step.
        10 => source_flight_impacts(1, 0, flight_frames, send_frame_ticks, fly_frame_ticks),
        11 => source_flight_impacts(3, 5, flight_frames, send_frame_ticks, fly_frame_ticks),
        13 => {
            let count = u64::from((learned_level / 2 + 2).min(6));
            (0..count)
                .map(|phase| {
                    source_one_shot_impact(phase as u16, source_magic_frame_delay(phase * 5))
                })
                .collect()
        }
        14 | 15 => vec![source_one_shot_impact(0, fall)],
        18 => (0..6)
            .map(|phase| source_one_shot_impact(phase, Duration::ZERO))
            .collect(),
        19 => (0..6)
            .map(|phase| {
                source_one_shot_impact(phase, source_magic_frame_delay(u64::from(phase) * 5))
            })
            .collect(),
        20 | 21 => (0..6)
            .map(|phase| {
                source_one_shot_impact(phase, fall + source_magic_frame_delay(u64::from(phase) * 5))
            })
            .collect(),
        22 => (0..10)
            .map(|phase| source_one_shot_impact(phase, Duration::ZERO))
            .collect(),
        23 => (0..80)
            .map(|phase| source_one_shot_impact(phase, Duration::ZERO))
            .collect(),
        24 => (0..10)
            .map(|phase| source_one_shot_impact(phase, source_magic_frame_delay(u64::from(phase))))
            .collect(),
        25 => (0..80)
            .map(|phase| {
                source_one_shot_impact(phase, source_magic_frame_delay(u64::from(phase % 10)))
            })
            .collect(),
        26 | 27 => {
            let lifetime_frames = if level.timing.duration > 0 {
                u64::from(level.timing.duration) * SOURCE_MAGIC_FRAMES_PER_SECOND
            } else {
                SOURCE_DEFAULT_PROJECTILE_FRAMES
            };
            let pulse_count = lifetime_frames.div_ceil(13).max(1);
            let mut phases = Vec::with_capacity((pulse_count * 9) as usize);
            for pulse in 0..pulse_count {
                for piece in 0..9u64 {
                    let initial = if move_code == 27 {
                        piece.abs_diff(4)
                    } else {
                        0
                    };
                    phases.push(source_one_shot_impact(
                        u16::try_from(pulse * 9 + piece).unwrap_or(u16::MAX - 1),
                        source_magic_frame_delay(initial + pulse * 13),
                    ));
                }
            }
            phases
        }
        8 => vec![source_one_shot_impact(0, target_flight)],
        _ => vec![source_one_shot_impact(
            SOURCE_ALL_GEOMETRY_PHASES,
            Duration::ZERO,
        )],
    }
}

const SOURCE_MAGIC_SIN: [i32; 32] = [
    -1024, -1004, -946, -851, -724, -569, -392, -200, 0, 200, 392, 569, 724, 851, 946, 1004, 1024,
    1004, 946, 851, 724, 569, 392, 200, 0, -200, -392, -569, -724, -851, -946, -1004,
];
const SOURCE_MAGIC_COS: [i32; 32] = [
    0, -200, -392, -569, -724, -851, -946, -1004, -1024, -1004, -946, -851, -724, -569, -392, -200,
    0, 200, 392, 569, 724, 851, 946, 1004, 1024, 1004, 946, 851, 724, 569, 392, 200,
];

fn source_area_rect_contains(
    center_x: i32,
    center_y: i32,
    target_x: u16,
    target_y: u16,
    range: i32,
) -> bool {
    let range = range.max(0);
    (center_x - i32::from(target_x)).abs() <= range
        && (center_y - i32::from(target_y)).abs() <= range / 2
}

fn source_direction_vector(
    actor_x: u16,
    actor_y: u16,
    destination_x: u16,
    destination_y: u16,
) -> (i32, i32) {
    let dx = i32::from(destination_x) - i32::from(actor_x);
    let dy = i32::from(destination_y) - i32::from(actor_y);
    let squared = i64::from(dx) * i64::from(dx) + i64::from(dy) * i64::from(dy);
    if squared <= 0 {
        return (0, 1024);
    }
    let distance = (squared as f64).sqrt() as i32;
    (dx * 1024 / distance, dy * 1024 / distance)
}

fn source_seed_next(seed: &mut u64) -> u32 {
    // The selected binary's global RNG is not portable. A cast-owned seed
    // preserves its observable rule (six independently scattered objects)
    // without trusting the browser or changing the pattern between release
    // and impact.
    *seed = seed
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    (*seed >> 32) as u32
}

fn source_random_region_centers(
    destination_x: u16,
    destination_y: u16,
    geometry_seed: u64,
) -> Vec<(i32, i32)> {
    let mut seed = geometry_seed;
    (0..6)
        .map(|_| {
            let mut random_x = (source_seed_next(&mut seed) % 4) as i32;
            let mut random_y = (source_seed_next(&mut seed) % 4) as i32;
            if source_seed_next(&mut seed) % 101 > 50 {
                random_x = -random_x;
            }
            if source_seed_next(&mut seed) % 101 > 50 {
                random_y = -random_y;
            }
            (
                i32::from(destination_x) + random_x * 32 + random_y * 32,
                i32::from(destination_y) + random_x * 16 - random_y * 16,
            )
        })
        .collect()
}

fn source_point_in_polygon(point: (i32, i32), vertices: &[(i32, i32)]) -> bool {
    let mut inside = false;
    let mut previous = vertices.len() - 1;
    for current in 0..vertices.len() {
        let (x1, y1) = vertices[current];
        let (x2, y2) = vertices[previous];
        if (y1 > point.1) != (y2 > point.1) {
            let crossing_x =
                i64::from(x2 - x1) * i64::from(point.1 - y1) / i64::from(y2 - y1) + i64::from(x1);
            if i64::from(point.0) < crossing_x {
                inside = !inside;
            }
        }
        previous = current;
    }
    inside
}

fn source_sector_only_contains(
    actor_x: u16,
    actor_y: u16,
    direction: u8,
    distance: i32,
    target_x: u16,
    target_y: u16,
) -> bool {
    const FLY_DIRECTION: [usize; 9] = [18, 14, 10, 6, 2, 30, 26, 22, 18];
    let direction = usize::from(direction.min(7));
    let distance = if distance > 0 { distance } else { 256 };
    let first = FLY_DIRECTION[direction + 1];
    let second = FLY_DIRECTION[direction];
    let vertices = [
        (
            i32::from(actor_x) + 16 * SOURCE_MAGIC_COS[first] / 1024,
            i32::from(actor_y) + 8 * SOURCE_MAGIC_SIN[first] / 1024,
        ),
        (
            i32::from(actor_x) + 16 * SOURCE_MAGIC_COS[second] / 1024,
            i32::from(actor_y) + 8 * SOURCE_MAGIC_SIN[second] / 1024,
        ),
        (
            i32::from(actor_x) + distance * SOURCE_MAGIC_COS[first] / 1024,
            i32::from(actor_y) + distance / 2 * SOURCE_MAGIC_SIN[first] / 1024,
        ),
        (
            i32::from(actor_x) + distance * SOURCE_MAGIC_COS[second] / 1024,
            i32::from(actor_y) + distance / 2 * SOURCE_MAGIC_SIN[second] / 1024,
        ),
    ];
    source_point_in_polygon((i32::from(target_x), i32::from(target_y)), &vertices)
}

fn source_ray_contains(
    origin_x: i32,
    origin_y: i32,
    ray_x: i32,
    ray_y: i32,
    isometric_half_y: bool,
    distance: i32,
    range: i32,
    target_x: u16,
    target_y: u16,
) -> bool {
    let point_x = i64::from(i32::from(target_x) - origin_x);
    let point_y =
        i64::from((i32::from(target_y) - origin_y) * if isometric_half_y { 2 } else { 1 });
    let distance = i64::from(if distance > 0 { distance } else { 600 });
    let range_squared = i64::from(range.max(0)).pow(2);
    let ray_x = i64::from(ray_x);
    let ray_y = i64::from(ray_y);
    let projection = point_x * ray_x + point_y * ray_y;
    if projection < 0 || projection > distance * 1024 {
        return false;
    }
    let cross = point_x * ray_y - point_y * ray_x;
    cross * cross <= range_squared * 1024 * 1024
}

fn source_circle_fly_ray_contains(
    actor_x: u16,
    actor_y: u16,
    ray_index: usize,
    distance: i32,
    range: i32,
    target_x: u16,
    target_y: u16,
) -> bool {
    source_ray_contains(
        i32::from(actor_x),
        i32::from(actor_y),
        SOURCE_MAGIC_COS[ray_index % 32],
        SOURCE_MAGIC_SIN[ray_index % 32],
        true,
        distance,
        range,
        target_x,
        target_y,
    )
}

fn source_circle_fly_contains(
    actor_x: u16,
    actor_y: u16,
    distance: i32,
    range: i32,
    target_x: u16,
    target_y: u16,
) -> bool {
    (0..32).any(|index| {
        source_circle_fly_ray_contains(actor_x, actor_y, index, distance, range, target_x, target_y)
    })
}

/// One source flying object: the origin `m_OrgX, m_OrgY`, the ray cosines
/// and `m_Circle` (halved Y step) of `geometry_phase` (KmMagicList.cpp
/// OnFlyParallelLine, OnFlySector, OnFlyCircle, OnFlyDelayLine, OnFlySingle/
/// MultiTrace). Every object moves `速度` per 40 ms along its own ray.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SourceFlightRay {
    origin_x: u16,
    origin_y: u16,
    ray_x: i32,
    ray_y: i32,
    half_y: bool,
}

fn source_projectile_step_vector(
    move_code: i32,
    geometry_phase: u16,
    actor_x: u16,
    actor_y: u16,
    destination_x: u16,
    destination_y: u16,
) -> Option<SourceFlightRay> {
    let toward = || source_direction_vector(actor_x, actor_y, destination_x, destination_y);
    let from_actor = |(ray_x, ray_y): (i32, i32), half_y| SourceFlightRay {
        origin_x: actor_x,
        origin_y: actor_y,
        ray_x,
        ray_y,
        half_y,
    };
    match move_code {
        2 => {
            let (ray_x, ray_y) = toward();
            let offset = i32::from(geometry_phase.min(6)) - 3;
            let clamp = |value: i32| value.clamp(0, i32::from(u16::MAX)) as u16;
            Some(SourceFlightRay {
                origin_x: clamp(i32::from(actor_x) + offset * 32 * ray_y / 1024),
                origin_y: clamp(i32::from(actor_y) - offset * 16 * ray_x / 1024),
                ray_x,
                ray_y,
                half_y: false,
            })
        }
        3 => {
            // The owner faces its destination (`KmNpc::DoMagic` GetDir).
            let direction = crate::movement::source_direction_from_vector(
                i32::from(destination_x) - i32::from(actor_x),
                i32::from(destination_y) - i32::from(actor_y),
            );
            let start = (i32::from(direction.min(7)) * 4 - 12).rem_euclid(32);
            let ray_index = (start + i32::from(geometry_phase.min(7))).rem_euclid(32) as usize;
            Some(from_actor(
                (SOURCE_MAGIC_SIN[ray_index], SOURCE_MAGIC_COS[ray_index]),
                true,
            ))
        }
        4 => {
            let ray_index = usize::from(geometry_phase.min(31));
            Some(from_actor(
                (SOURCE_MAGIC_COS[ray_index], SOURCE_MAGIC_SIN[ray_index]),
                true,
            ))
        }
        1 | 5 | 10 | 11 => Some(from_actor(toward(), false)),
        _ => None,
    }
}

fn source_projectile_position(ray: SourceFlightRay, distance: i32) -> (i32, i32) {
    (
        i32::from(ray.origin_x) + distance * ray.ray_x / 1024,
        i32::from(ray.origin_y)
            + if ray.half_y {
                distance / 2 * ray.ray_y / 1024
            } else {
                distance * ray.ray_y / 1024
            },
    )
}

fn source_projectile_world_point(ray: SourceFlightRay, distance: i32) -> (u16, u16) {
    let (x, y) = source_projectile_position(ray, distance);
    (
        u16::try_from(x.clamp(0, i32::from(u16::MAX))).expect("clamped projectile x"),
        u16::try_from(y.clamp(0, i32::from(u16::MAX))).expect("clamped projectile y"),
    )
}

#[cfg(test)]
/// Return the first point collision-checked by one 25 Hz projectile step.
///
/// `KmMagic::CheckObst(begin, end)` starts at `begin * speed`; it does not
/// recheck the segment between the caster and that point on every activation.
#[allow(clippy::too_many_arguments)]
pub(crate) fn source_projectile_step_startpoint(
    move_code: i32,
    geometry_phase: u16,
    projectile_begin: u16,
    actor_x: u16,
    actor_y: u16,
    destination_x: u16,
    destination_y: u16,
    speed: i32,
) -> Option<(u16, u16)> {
    let ray = source_projectile_step_vector(
        move_code,
        geometry_phase,
        actor_x,
        actor_y,
        destination_x,
        destination_y,
    )?;
    let distance = i32::from(projectile_begin).saturating_mul(speed.max(1));
    Some(source_projectile_world_point(ray, distance))
}

/// Return the last point collision-checked by one 25 Hz projectile step.
///
/// This is used to stop a server-owned object at a wall even when no entity
/// occupies that frame's collision rectangles.
#[allow(clippy::too_many_arguments)]
pub(crate) fn source_projectile_step_endpoint(
    move_code: i32,
    geometry_phase: u16,
    projectile_end: u16,
    actor_x: u16,
    actor_y: u16,
    destination_x: u16,
    destination_y: u16,
    speed: i32,
) -> Option<(u16, u16)> {
    if projectile_end == 0 {
        return None;
    }
    let ray = source_projectile_step_vector(
        move_code,
        geometry_phase,
        actor_x,
        actor_y,
        destination_x,
        destination_y,
    )?;
    let speed = speed.max(1);
    let distance = i32::from(projectile_end)
        .saturating_mul(speed)
        .saturating_sub(1)
        .max(0);
    Some(source_projectile_world_point(ray, distance))
}

/// Where the hit test of a step begins.
///
/// The original never tests the first `2 * speed` px of a flight. Its monsters
/// held their cell, so nobody stood that close. Nobody holds a cell in 3.0: a
/// hero can stand on the monster, and every shot flew past it. So an object
/// aimed at one target (move 1, 5, 10 and 11) is tested from the caster on. A
/// fan or a circle keeps the gap; all its objects would hit at once.
pub(crate) fn first_hit_sample(move_code: i32, projectile_begin: u16) -> u16 {
    if projectile_begin == FIRST_FLIGHT_SAMPLE && matches!(move_code, 1 | 5 | 10 | 11) {
        0
    } else {
        projectile_begin
    }
}

/// Return the first exact source sample whose collision rectangle contains
/// the target during one projectile activation.
#[allow(clippy::too_many_arguments)]
pub(crate) fn source_projectile_step_hit_point(
    move_code: i32,
    geometry_phase: u16,
    projectile_begin: u16,
    projectile_end: u16,
    actor_x: u16,
    actor_y: u16,
    destination_x: u16,
    destination_y: u16,
    speed: i32,
    range: i32,
    target_x: u16,
    target_y: u16,
) -> Option<(u16, u16)> {
    if projectile_end <= projectile_begin {
        return None;
    }
    let ray = source_projectile_step_vector(
        move_code,
        geometry_phase,
        actor_x,
        actor_y,
        destination_x,
        destination_y,
    )?;
    let speed = speed.max(1);
    let begin = i32::from(projectile_begin).saturating_mul(speed);
    let end = i32::from(projectile_end).saturating_mul(speed);
    // The step is a straight line, so a target clear of the box around it is
    // clear of every unit of it. That is nearly everyone on a map.
    let (first_x, first_y) = source_projectile_position(ray, begin);
    let (last_x, last_y) = source_projectile_position(ray, end - 1);
    let clear = |target: u16, first: i32, last: i32, range: i32| {
        let target = i32::from(target);
        target < first.min(last) - range || target > first.max(last) + range
    };
    let reach = range.max(0);
    if clear(target_x, first_x, last_x, reach) || clear(target_y, first_y, last_y, reach / 2) {
        return None;
    }
    (begin..end).find_map(|distance| {
        let (x, y) = source_projectile_position(ray, distance);
        source_area_rect_contains(x, y, target_x, target_y, range)
            .then(|| source_projectile_world_point(ray, distance))
    })
}

/// Return the first exact source sample accepted by a caller-owned collision
/// predicate during one projectile activation.
#[allow(clippy::too_many_arguments)]
pub(crate) fn source_projectile_step_first_point_where(
    move_code: i32,
    geometry_phase: u16,
    projectile_begin: u16,
    projectile_end: u16,
    actor_x: u16,
    actor_y: u16,
    destination_x: u16,
    destination_y: u16,
    speed: i32,
    mut predicate: impl FnMut(u16, u16) -> bool,
) -> Option<(u16, u16)> {
    if projectile_end <= projectile_begin {
        return None;
    }
    let ray = source_projectile_step_vector(
        move_code,
        geometry_phase,
        actor_x,
        actor_y,
        destination_x,
        destination_y,
    )?;
    let speed = speed.max(1);
    let begin = i32::from(projectile_begin).saturating_mul(speed);
    let end = i32::from(projectile_end).saturating_mul(speed);
    (begin..end).find_map(|distance| {
        let point = source_projectile_world_point(ray, distance);
        predicate(point.0, point.1).then_some(point)
    })
}

#[cfg(test)]
/// Test the exact collision rectangles traversed during one source 40 ms
/// projectile activation. Tracking destinations are supplied from the
/// authoritative entity's current coordinates by the caller.
#[allow(clippy::too_many_arguments)]
pub(crate) fn source_projectile_step_contains(
    move_code: i32,
    geometry_phase: u16,
    projectile_begin: u16,
    projectile_end: u16,
    actor_x: u16,
    actor_y: u16,
    destination_x: u16,
    destination_y: u16,
    speed: i32,
    range: i32,
    max_distance: i32,
    target_x: u16,
    target_y: u16,
) -> bool {
    if projectile_begin == 0 && projectile_end == 0 {
        return source_movement_phase_contains(
            move_code,
            geometry_phase,
            actor_x,
            actor_y,
            destination_x,
            destination_y,
            0,
            0,
            range,
            max_distance,
            target_x,
            target_y,
        );
    }
    source_projectile_step_hit_point(
        move_code,
        geometry_phase,
        projectile_begin,
        projectile_end,
        actor_x,
        actor_y,
        destination_x,
        destination_y,
        speed,
        range,
        target_x,
        target_y,
    )
    .is_some()
}

/// Test an authoritative NPC against the raw selected-client movement shape.
///
/// This is deliberately separate from the selected server's broad
/// caster/destination anti-cheat rectangles; both gates must pass.
pub(crate) fn source_movement_contains(
    move_code: i32,
    actor_x: u16,
    actor_y: u16,
    destination_x: u16,
    destination_y: u16,
    direction: u8,
    geometry_seed: u64,
    range: i32,
    distance: i32,
    target_x: u16,
    target_y: u16,
) -> bool {
    match move_code {
        1 | 5 | 8 => source_movement_phase_contains(
            move_code,
            0,
            actor_x,
            actor_y,
            destination_x,
            destination_y,
            direction,
            geometry_seed,
            range,
            distance,
            target_x,
            target_y,
        ),
        2 => (0..7).any(|phase| {
            source_movement_phase_contains(
                move_code,
                phase,
                actor_x,
                actor_y,
                destination_x,
                destination_y,
                direction,
                geometry_seed,
                range,
                distance,
                target_x,
                target_y,
            )
        }),
        3 => (0..8).any(|phase| {
            source_movement_phase_contains(
                move_code,
                phase,
                actor_x,
                actor_y,
                destination_x,
                destination_y,
                direction,
                geometry_seed,
                range,
                distance,
                target_x,
                target_y,
            )
        }),
        0 | 17 => source_area_rect_contains(
            i32::from(actor_x),
            i32::from(actor_y),
            target_x,
            target_y,
            range,
        ),
        4 => source_circle_fly_contains(actor_x, actor_y, distance, range, target_x, target_y),
        16 | 28 => source_area_rect_contains(
            i32::from(destination_x),
            i32::from(destination_y),
            target_x,
            target_y,
            range,
        ),
        18..=21 => source_random_region_centers(destination_x, destination_y, geometry_seed)
            .into_iter()
            .any(|(x, y)| source_area_rect_contains(x, y, target_x, target_y, range)),
        22 | 24 => {
            let (cos_x, cos_y) =
                source_direction_vector(actor_x, actor_y, destination_x, destination_y);
            (1..=10).any(|step| {
                source_area_rect_contains(
                    i32::from(actor_x) + step * 32 * cos_x / 1024,
                    i32::from(actor_y) + step * 32 * cos_y / 1024,
                    target_x,
                    target_y,
                    range,
                )
            })
        }
        23 | 25 => {
            let mut fly_direction = (i32::from(direction.min(7)) * 4 - 12).rem_euclid(32) as usize;
            (0..8).any(|_| {
                let current = fly_direction;
                fly_direction = (fly_direction + 1) % 32;
                (1..=10).any(|step| {
                    source_area_rect_contains(
                        i32::from(actor_x) + step * 32 * SOURCE_MAGIC_SIN[current] / 1024,
                        i32::from(actor_y) + step * 16 * SOURCE_MAGIC_COS[current] / 1024,
                        target_x,
                        target_y,
                        range,
                    )
                })
            })
        }
        26 | 27 => (-4..=4).any(|offset| {
            let (x, y) = match direction.min(7) {
                0 | 4 => (
                    i32::from(destination_x) + offset * 32,
                    i32::from(destination_y),
                ),
                1 | 5 => (
                    i32::from(destination_x) + offset * 32,
                    i32::from(destination_y) + offset * 16,
                ),
                2 | 6 => (
                    i32::from(destination_x),
                    i32::from(destination_y) + offset * 16,
                ),
                _ => (
                    i32::from(destination_x) + offset * 32,
                    i32::from(destination_y) - offset * 16,
                ),
            };
            source_area_rect_contains(x, y, target_x, target_y, range)
        }),
        29 => {
            source_sector_only_contains(actor_x, actor_y, direction, distance, target_x, target_y)
        }
        // Locked and tracking objects are narrowed to the selected target by
        // the caller. Unknown movement values fail closed.
        10..=15 | 30 => true,
        _ => false,
    }
}

/// Test one concrete `KmMagicList` object rather than the union of its
/// movement pattern. `SOURCE_ALL_GEOMETRY_PHASES` retains the single-object
/// and compatibility path.
#[allow(clippy::too_many_arguments)]
pub(crate) fn source_movement_phase_contains(
    move_code: i32,
    geometry_phase: u16,
    actor_x: u16,
    actor_y: u16,
    destination_x: u16,
    destination_y: u16,
    direction: u8,
    geometry_seed: u64,
    range: i32,
    distance: i32,
    target_x: u16,
    target_y: u16,
) -> bool {
    if geometry_phase == SOURCE_ALL_GEOMETRY_PHASES {
        return source_movement_contains(
            move_code,
            actor_x,
            actor_y,
            destination_x,
            destination_y,
            direction,
            geometry_seed,
            range,
            distance,
            target_x,
            target_y,
        );
    }
    match move_code {
        1 | 5 | 8 => {
            let (ray_x, ray_y) =
                source_direction_vector(actor_x, actor_y, destination_x, destination_y);
            source_ray_contains(
                i32::from(actor_x),
                i32::from(actor_y),
                ray_x,
                ray_y,
                false,
                distance,
                range,
                target_x,
                target_y,
            )
        }
        2 => {
            let (ray_x, ray_y) =
                source_direction_vector(actor_x, actor_y, destination_x, destination_y);
            let offset = i32::from(geometry_phase.min(6)) - 3;
            source_ray_contains(
                i32::from(actor_x) + offset * 32 * ray_y / 1024,
                i32::from(actor_y) - offset * 16 * ray_x / 1024,
                ray_x,
                ray_y,
                false,
                distance,
                range,
                target_x,
                target_y,
            )
        }
        3 => {
            let start = (i32::from(direction.min(7)) * 4 - 12).rem_euclid(32);
            let ray_index = (start + i32::from(geometry_phase.min(7))).rem_euclid(32) as usize;
            source_ray_contains(
                i32::from(actor_x),
                i32::from(actor_y),
                SOURCE_MAGIC_SIN[ray_index],
                SOURCE_MAGIC_COS[ray_index],
                true,
                distance,
                range,
                target_x,
                target_y,
            )
        }
        4 => source_circle_fly_ray_contains(
            actor_x,
            actor_y,
            usize::from(geometry_phase.min(31)),
            distance,
            range,
            target_x,
            target_y,
        ),
        18..=21 => source_random_region_centers(destination_x, destination_y, geometry_seed)
            .get(usize::from(geometry_phase.min(5)))
            .is_some_and(|&(x, y)| source_area_rect_contains(x, y, target_x, target_y, range)),
        22 | 24 => {
            let (cos_x, cos_y) =
                source_direction_vector(actor_x, actor_y, destination_x, destination_y);
            let step = i32::from(geometry_phase.min(9)) + 1;
            source_area_rect_contains(
                i32::from(actor_x) + step * 32 * cos_x / 1024,
                i32::from(actor_y) + step * 32 * cos_y / 1024,
                target_x,
                target_y,
                range,
            )
        }
        23 | 25 => {
            let phase = geometry_phase.min(79);
            let ray = i32::from(phase / 10);
            let step = i32::from(phase % 10) + 1;
            let start = (i32::from(direction.min(7)) * 4 - 12).rem_euclid(32);
            let ray_index = (start + ray).rem_euclid(32) as usize;
            source_area_rect_contains(
                i32::from(actor_x) + step * 32 * SOURCE_MAGIC_SIN[ray_index] / 1024,
                i32::from(actor_y) + step * 16 * SOURCE_MAGIC_COS[ray_index] / 1024,
                target_x,
                target_y,
                range,
            )
        }
        26 | 27 => {
            let offset = i32::from(geometry_phase % 9) - 4;
            let (x, y) = match direction.min(7) {
                0 | 4 => (
                    i32::from(destination_x) + offset * 32,
                    i32::from(destination_y),
                ),
                1 | 5 => (
                    i32::from(destination_x) + offset * 32,
                    i32::from(destination_y) + offset * 16,
                ),
                2 | 6 => (
                    i32::from(destination_x),
                    i32::from(destination_y) + offset * 16,
                ),
                _ => (
                    i32::from(destination_x) + offset * 32,
                    i32::from(destination_y) - offset * 16,
                ),
            };
            source_area_rect_contains(x, y, target_x, target_y, range)
        }
        _ => source_movement_contains(
            move_code,
            actor_x,
            actor_y,
            destination_x,
            destination_y,
            direction,
            geometry_seed,
            range,
            distance,
            target_x,
            target_y,
        ),
    }
}

/// Return the selected-client visual anchor for one completed geometry
/// object. Damage containment and presentation must use the same phase math;
/// otherwise non-projectile area skills finish server-side without ever
/// telling the client where to play their declared explosion.
#[allow(clippy::too_many_arguments)]
pub(crate) fn source_movement_phase_center(
    move_code: i32,
    geometry_phase: u16,
    actor_x: u16,
    actor_y: u16,
    destination_x: u16,
    destination_y: u16,
    direction: u8,
    geometry_seed: u64,
) -> (u16, u16) {
    let clamp = |value: i32| value.clamp(0, i32::from(u16::MAX)) as u16;
    match move_code {
        17 | 29 => (actor_x, actor_y),
        18..=21 => source_random_region_centers(destination_x, destination_y, geometry_seed)
            .get(usize::from(geometry_phase.min(5)))
            .map(|&(x, y)| (clamp(x), clamp(y)))
            .unwrap_or((destination_x, destination_y)),
        22 | 24 => {
            let (cos_x, cos_y) =
                source_direction_vector(actor_x, actor_y, destination_x, destination_y);
            let step = i32::from(geometry_phase.min(9)) + 1;
            (
                clamp(i32::from(actor_x) + step * 32 * cos_x / 1024),
                clamp(i32::from(actor_y) + step * 32 * cos_y / 1024),
            )
        }
        23 | 25 => {
            let phase = geometry_phase.min(79);
            let ray = i32::from(phase / 10);
            let step = i32::from(phase % 10) + 1;
            let start = (i32::from(direction.min(7)) * 4 - 12).rem_euclid(32);
            let ray_index = (start + ray).rem_euclid(32) as usize;
            (
                clamp(i32::from(actor_x) + step * 32 * SOURCE_MAGIC_SIN[ray_index] / 1024),
                clamp(i32::from(actor_y) + step * 16 * SOURCE_MAGIC_COS[ray_index] / 1024),
            )
        }
        26 | 27 => {
            let offset = i32::from(geometry_phase % 9) - 4;
            let (x, y) = match direction.min(7) {
                0 | 4 => (
                    i32::from(destination_x) + offset * 32,
                    i32::from(destination_y),
                ),
                1 | 5 => (
                    i32::from(destination_x) + offset * 32,
                    i32::from(destination_y) + offset * 16,
                ),
                2 | 6 => (
                    i32::from(destination_x),
                    i32::from(destination_y) + offset * 16,
                ),
                _ => (
                    i32::from(destination_x) + offset * 32,
                    i32::from(destination_y) - offset * 16,
                ),
            };
            (clamp(x), clamp(y))
        }
        _ => (destination_x, destination_y),
    }
}

/// Source `m_X, m_Y` when a completed magic object enters MAGIC_BLOW.
///
/// Extends [`source_movement_phase_center`] with `m_Pos = 位置 * 16`, which
/// `KmMagic` adds to Y for OWNER, LOCK (with a victim), fall, wall and
/// SECTOR objects but never for MAGIC_FIXED or flying objects
/// (KmMagic.cpp:167-199, 252, 382-410, 440, 479). Eight-direction OWNER and
/// SECTOR objects blow at fixed offsets from the caster (KmMagic.cpp:231-232,
/// 274-275), and sloped falls stop `350 - n * 速度` short of the landing X.
/// `victim` is the selected OWNER/LOCK `m_Victim` position.
#[allow(clippy::too_many_arguments)]
pub(crate) fn source_blow_point(
    move_code: i32,
    source_directions: i32,
    position: i32,
    speed: i32,
    geometry_phase: u16,
    actor_x: u16,
    actor_y: u16,
    destination_x: u16,
    destination_y: u16,
    direction: u8,
    geometry_seed: u64,
    victim: Option<(u16, u16)>,
) -> (u16, u16) {
    let clamp = |value: i32| value.clamp(0, i32::from(u16::MAX)) as u16;
    let offset =
        |(x, y): (u16, u16), dx: i32, dy: i32| (clamp(i32::from(x) + dx), clamp(i32::from(y) + dy));
    let ground = position.saturating_mul(16);
    let actor = (actor_x, actor_y);
    let center = source_movement_phase_center(
        move_code,
        geometry_phase,
        actor_x,
        actor_y,
        destination_x,
        destination_y,
        direction,
        geometry_seed,
    );
    match move_code {
        0 | 17 if source_directions == 8 => {
            const FLY_DIR: [usize; 8] = [16, 12, 8, 4, 0, 28, 24, 20];
            let ray = FLY_DIR[usize::from(direction.min(7))];
            offset(
                actor,
                10 * SOURCE_MAGIC_COS[ray] / 1024,
                16 * SOURCE_MAGIC_SIN[ray] / 1024,
            )
        }
        0 => offset(victim.unwrap_or(actor), 0, ground),
        17 => offset(actor, 0, ground),
        29 if source_directions == 8 => {
            let (cos_x, cos_y) =
                source_direction_vector(actor_x, actor_y, destination_x, destination_y);
            offset(actor, 32 * cos_x / 1024, 16 * cos_y / 1024)
        }
        29 => offset(actor, 0, ground),
        12 | 13 | 30 => match victim {
            Some(victim) => offset(victim, 0, ground),
            None => center,
        },
        14 | 20 | 26..=28 => offset(center, 0, ground),
        15 | 21 => {
            let speed = speed.max(1);
            let height = 350 - (349 / speed + 1) * speed;
            offset(center, height, ground)
        }
        _ => center,
    }
}

// ── Skill catalogue ─────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default)]
pub struct SkillCatalogue {
    /// Unambiguous name index; production resolves by id or `learned_by_name`.
    #[cfg_attr(not(test), allow(dead_code))]
    pub by_name: HashMap<String, SkillTemplate>,
    pub by_id: HashMap<String, SkillTemplate>,
    /// Legacy name-only save resolver restricted to definitions that can
    /// actually occupy a player's learned-skill list. Monster, weather,
    /// effect, and flying definitions may share display names but are not
    /// valid migration candidates.
    learned_by_name: HashMap<String, SkillTemplate>,
    /// Server-task `Summon(path, level)` skills are transient item/event
    /// definitions rather than learned combat skills, but share this runtime
    /// dependency so every task VM receives one selected-source catalogue.
    pub summons: crate::summons::SourceSummonCatalogue,
    /// Versioned new-character F1–F10 layout, validated against this
    /// catalogue by `load_required` (docs/default-quick-bar.md).
    pub default_quick_bar: crate::default_quick_bar::DefaultQuickBar,
}

fn skill_string(value: Option<&str>, field: &str) -> anyhow::Result<String> {
    value
        .map(str::to_owned)
        .with_context(|| format!("skill catalogue is missing {field}"))
}

fn decode_skill_attack(value: p::SkillAttackStorage<'_>) -> SkillAttack {
    SkillAttack {
        phys: value.phys(),
        magic: value.magic(),
        fire: value.fire(),
        lightning: value.lightning(),
        ice: value.ice(),
        poison: value.poison(),
    }
}

fn decode_skill_level(value: p::SkillLevelStorage<'_>) -> anyhow::Result<SkillLevel> {
    let costs = value.costs().context("skill level is missing costs")?;
    let bonus = value
        .stat_bonus()
        .context("skill level is missing stat bonus")?;
    let timing = value.timing().context("skill level is missing timing")?;
    let mut effects = HashMap::new();
    for effect in value.effects().context("skill level is missing effects")? {
        let key = skill_string(effect.key(), "effect key")?;
        if effects.insert(key.clone(), effect.value()).is_some() {
            bail!("skill level contains duplicate effect '{key}'")
        }
    }
    Ok(SkillLevel {
        req_level: value.req_level(),
        fight_point_cost: value.fight_point_cost(),
        req_numen: value.req_numen(),
        req_skill: skill_string(value.req_skill(), "required skill")?,
        req_skill_level: value.req_skill_level(),
        req_item: skill_string(value.req_item(), "required item")?,
        percent: value.percent(),
        wu_xing_code: value.wu_xing_code(),
        summon: value.summon(),
        appendable: value.appendable(),
        costs: SkillCosts {
            mana: costs.mana(),
            thew: costs.thew(),
            life: costs.life(),
            dander: costs.dander(),
            numen: costs.numen(),
        },
        attack: value.attack().map(decode_skill_attack),
        defend: value.defend().map(decode_skill_attack),
        stat_bonus: SkillStatBonus {
            bonus_life: bonus.bonus_life(),
            bonus_thew: bonus.bonus_thew(),
            bonus_mana: bonus.bonus_mana(),
            bonus_accuracy: bonus.bonus_accuracy(),
            bonus_dodge: bonus.bonus_dodge(),
        },
        timing: SkillTiming {
            cooldown: timing.cooldown(),
            duration: timing.duration(),
            cast_delay: timing.cast_delay(),
            aoe_range: timing.aoe_range(),
            max_distance: timing.max_distance(),
            projectile_speed: timing.projectile_speed(),
            is_ultimate: timing.is_ultimate(),
        },
        effects,
    })
}

fn decode_skill_semantic(value: p::SkillSemanticStorage<'_>) -> anyhow::Result<SkillSemantic> {
    let outcomes = value
        .outcomes()
        .context("skill semantic plan is missing outcomes")?
        .iter()
        .map(|outcome| SkillOutcomeSemantic {
            kind: outcome.kind(),
            channel: outcome.channel(),
            operation: outcome.operation(),
            lifecycle: outcome.lifecycle(),
            value_source: outcome.value_source(),
        })
        .collect();
    Ok(SkillSemantic {
        activation: value.activation(),
        function: value.function(),
        target: value.target(),
        delivery: value.delivery(),
        outcomes,
    })
}

fn decode_skill_template(value: p::SkillTemplateStorage<'_>) -> anyhow::Result<SkillTemplate> {
    let unlock = value.unlock().context("skill template is missing unlock")?;
    let anim = value
        .anim_timing()
        .context("skill template is missing animation timing")?;
    Ok(SkillTemplate {
        id: skill_string(value.id(), "id")?,
        name: skill_string(value.name(), "name")?,
        description: skill_string(value.description(), "description")?,
        profession: skill_string(value.profession(), "profession")?,
        school: skill_string(value.school(), "school")?,
        func: skill_string(value.func(), "function")?,
        func_name: skill_string(value.func_name(), "function name")?,
        kind: value.kind(),
        target: skill_string(value.target(), "target")?,
        target_code: skill_string(value.target_code(), "target code")?,
        wu_xing: skill_string(value.wu_xing(), "wu xing")?,
        req_profession: skill_string(value.req_profession(), "required profession")?,
        max_level: value.max_level(),
        damage_cap: value.damage_cap(),
        damage_hits: value.damage_hits(),
        attack_range: value.attack_range(),
        move_code: value.move_code(),
        move_type: skill_string(value.move_type(), "move type")?,
        direction: value.direction(),
        position: value.position(),
        follow: value.follow_(),
        cast_action: value.cast_action(),
        appendable: value.appendable(),
        unlock: SkillUnlock {
            req_level: unlock.req_level(),
            fight_point_cost: unlock.fight_point_cost(),
            req_numen: unlock.req_numen(),
            req_skill: skill_string(unlock.req_skill(), "unlock required skill")?,
            req_skill_level: unlock.req_skill_level(),
            req_item: skill_string(unlock.req_item(), "unlock required item")?,
        },
        runtime_base: decode_skill_level(
            value
                .runtime_base()
                .context("skill template is missing runtime base")?,
        )?,
        levels: value
            .levels()
            .context("skill template is missing levels")?
            .iter()
            .map(decode_skill_level)
            .collect::<anyhow::Result<Vec<_>>>()?,
        anim_timing: SkillAnimationTiming {
            cast_time: skill_string(anim.cast_time(), "cast time")?,
            fly_time: skill_string(anim.fly_time(), "fly time")?,
            explode_time: skill_string(anim.explode_time(), "explode time")?,
        },
        semantic: decode_skill_semantic(
            value
                .semantic()
                .context("skill template is missing typed semantic plan")?,
        )?,
    })
}

impl SkillCatalogue {
    fn load_catalogue(data_dir: &Path) -> anyhow::Result<Self> {
        let mut by_name = HashMap::new();
        let mut by_id = HashMap::new();
        let mut learned_by_name = HashMap::new();
        let summons = crate::summons::SourceSummonCatalogue::default();
        let catalogue_path = data_dir.join("skills/catalogue.fbs");
        let raw = std::fs::read(&catalogue_path).with_context(|| {
            format!("read required skill catalogue {}", catalogue_path.display())
        })?;
        let catalogue = flatbuffers::size_prefixed_root::<p::SkillCatalogueStorage>(&raw)
            .with_context(|| {
                format!(
                    "verify required skill catalogue {}",
                    catalogue_path.display()
                )
            })?;
        if catalogue.schema_version() != 2 {
            bail!(
                "unsupported skill catalogue schema {} in {}",
                catalogue.schema_version(),
                catalogue_path.display(),
            );
        }
        let encoded = catalogue
            .skills()
            .context("skill catalogue has no definitions")?;
        if catalogue.source_file_count() as usize != encoded.len() {
            bail!(
                "skill catalogue source count {} does not match {} entries",
                catalogue.source_file_count(),
                encoded.len(),
            );
        }
        if encoded.is_empty() {
            bail!("skill catalogue contains no selected-source entries");
        }
        let mut ambiguous_names = HashSet::new();
        let mut ambiguous_learned_names = HashSet::new();
        for encoded_template in encoded {
            let template = decode_skill_template(encoded_template)?;
            if is_player_learnable_template(&template) {
                validate_player_semantic(&template)?;
            }
            if template.id.trim().is_empty() || template.name.trim().is_empty() {
                bail!("skill catalogue contains an empty id or display name");
            }
            if by_id.contains_key(&template.id) {
                bail!("duplicate skill id '{}'", template.id);
            }
            if ambiguous_names.contains(&template.name) {
                // Retain the stable id below while keeping the display alias
                // unavailable.
            } else if by_name.remove(&template.name).is_some() {
                ambiguous_names.insert(template.name.clone());
            } else {
                by_name.insert(template.name.clone(), template.clone());
            }
            if is_player_learnable_template(&template) {
                if ambiguous_learned_names.contains(&template.name) {
                    // A second conflict remains fatal below.
                } else if learned_by_name.remove(&template.name).is_some() {
                    ambiguous_learned_names.insert(template.name.clone());
                } else {
                    learned_by_name.insert(template.name.clone(), template.clone());
                }
            }
            by_id.insert(template.id.clone(), template);
        }
        if !ambiguous_learned_names.is_empty() {
            let mut names = ambiguous_learned_names.into_iter().collect::<Vec<_>>();
            names.sort();
            bail!(
                "skill catalogue has ambiguous player-learnable display names: {}",
                names.join(", "),
            );
        }

        tracing::info!(
            "Loaded {} skill templates ({} unambiguous display names, {} legacy learned aliases)",
            by_id.len(),
            by_name.len(),
            learned_by_name.len(),
        );
        Ok(Self {
            by_name,
            by_id,
            learned_by_name,
            summons,
            default_quick_bar: Default::default(),
        })
    }

    #[cfg(test)]
    /// Compatibility loader for reduced unit-test fixtures. Production uses
    /// `load_required` and fails startup if the selected catalogue is missing
    /// or malformed.
    pub fn load(data_dir: &Path) -> Self {
        match Self::load_catalogue(data_dir) {
            Ok(catalogue) => catalogue,
            Err(error) => {
                tracing::warn!("Unable to load skill catalogue: {error:#}");
                Self::default()
            }
        }
    }

    /// Production loader: both learned skills and task summons are selected
    /// authoritative inputs and must fail startup when absent or stale.
    pub fn load_required(data_dir: &Path) -> anyhow::Result<Self> {
        let mut catalogue = Self::load_catalogue(data_dir)?;
        catalogue.summons = crate::summons::SourceSummonCatalogue::load(data_dir)?;
        catalogue.default_quick_bar =
            crate::default_quick_bar::DefaultQuickBar::load(data_dir, &catalogue)?;
        tracing::info!(
            "Loaded {} selected source summon skills",
            catalogue.summons.len()
        );
        Ok(catalogue)
    }

    #[cfg(test)]
    pub fn get_by_name(&self, name: &str) -> Option<&SkillTemplate> {
        self.by_name.get(name)
    }

    pub fn get_by_id(&self, id: &str) -> Option<&SkillTemplate> {
        self.by_id.get(id)
    }

    /// Resolve a task-script `AddSkill` file reference to the selected source
    /// catalogue identity.
    ///
    /// Six shipped task calls use historical life-skill filenames that are
    /// not present in the selected archive. The Windows-visible display names
    /// identify their surviving canonical files unambiguously, so keep these
    /// aliases explicit rather than manufacturing duplicate templates.
    pub fn player_template_for_source_reference(&self, id: &str) -> Option<&SkillTemplate> {
        let canonical = match id {
            "生活/制帽" => xlqy3_shared::tr!("生活/头戴"),
            "生活/制护腕" => xlqy3_shared::tr!("生活/腕戴"),
            "生活/制武器" => xlqy3_shared::tr!("生活/武器"),
            "生活/制衣服" => xlqy3_shared::tr!("生活/身穿"),
            "生活/采矿" => xlqy3_shared::tr!("生活/挖矿"),
            _ => id,
        };
        self.by_id
            .iter()
            .find(|(candidate, _)| candidate.eq_ignore_ascii_case(canonical))
            .map(|(_, template)| template)
            .filter(|template| is_player_learnable_template(template))
    }

    /// Resolve a learned entry by stable identity and verify that the retained
    /// display name belongs to the same selected-source template.
    pub fn template_for_entry(&self, entry: &SkillEntry) -> Option<&SkillTemplate> {
        let template = if entry.skill_id.is_empty() {
            self.learned_by_name.get(&entry.name)?
        } else {
            self.by_id.get(&entry.skill_id)?
        };
        (is_player_learnable_template(template) && template.name == entry.name).then_some(template)
    }

    /// Migrate historical name-only entries and reject unknown, forged,
    /// duplicate, or non-player catalogue identities before session admission.
    pub fn normalize_player_skills(&self, player: &mut PlayerState) -> anyhow::Result<bool> {
        let mut changed = false;
        let mut seen_ids = HashSet::new();
        for entry in &mut player.skills {
            let template = if entry.skill_id.is_empty() {
                self.learned_by_name.get(&entry.name).ok_or_else(|| {
                    anyhow::anyhow!(
                        "legacy learned skill '{}' has no unique player catalogue identity",
                        entry.name,
                    )
                })?
            } else {
                self.by_id.get(&entry.skill_id).ok_or_else(|| {
                    anyhow::anyhow!(
                        "learned skill '{}' references unknown source id '{}'",
                        entry.name,
                        entry.skill_id,
                    )
                })?
            };
            if !is_player_learnable_template(template) {
                bail!(
                    "learned skill '{}' references non-player source id '{}'",
                    entry.name,
                    template.id,
                );
            }
            if template.name != entry.name {
                bail!(
                    "learned skill id '{}' names '{}' but save retained '{}'",
                    template.id,
                    template.name,
                    entry.name,
                );
            }
            if !seen_ids.insert(template.id.clone()) {
                bail!("learned skill id '{}' appears more than once", template.id);
            }
            if entry.skill_id.is_empty() {
                entry.skill_id = template.id.clone();
                changed = true;
            }
        }
        Ok(changed)
    }

    /// Validate the durable selected-client `m_QuickSkill` identities.
    ///
    /// Quick entries are a unique ordered subset of learned skills. Level zero
    /// remains legal after a source reset (casting rejects it later), while
    /// passive and life skills can never enter the bar through the Windows UI.
    pub fn normalize_player_quick_skills(&self, player: &PlayerState) -> anyhow::Result<()> {
        let mut seen = HashSet::new();
        for (slot, skill_id) in player.quick_skill_ids.iter().enumerate() {
            if skill_id.is_empty() {
                continue;
            }
            let entry = player
                .skills
                .iter()
                .find(|entry| entry.skill_id == *skill_id)
                .ok_or_else(|| {
                    anyhow::anyhow!(
                        "quick skill slot {} references unlearned source id '{}'",
                        slot,
                        skill_id,
                    )
                })?;
            let template = self.template_for_entry(entry).ok_or_else(|| {
                anyhow::anyhow!(
                    "quick skill slot {} cannot resolve learned source id '{}'",
                    slot,
                    skill_id,
                )
            })?;
            let function = source_skill_function(template).ok_or_else(|| {
                anyhow::anyhow!(
                    "quick skill slot {} references unsupported source function for '{}'",
                    slot,
                    skill_id,
                )
            })?;
            if function.active_cast_rejection().is_some() {
                bail!(
                    "quick skill slot {} references non-placeable source id '{}'",
                    slot,
                    skill_id,
                );
            }
            if !seen.insert(skill_id) {
                bail!("quick skill id '{}' appears more than once", skill_id);
            }
        }
        Ok(())
    }

    #[cfg(test)]
    /// Resolve the source `m_Function`/`m_Kind` pair retained by a learned
    /// skill entry.
    ///
    /// Historical web saves contain only the display name, while the Windows
    /// character file stores the stable skill path.  A display name can name
    /// more than one catalogue entry, so `by_name` deliberately rejects those
    /// aliases.  ResetFightPoint only needs the two source classification
    /// fields; accept an alias when every matching source entry agrees on
    /// both, and fail closed if a future catalogue introduces a conflict.
    pub fn source_classification_by_name(&self, name: &str) -> Option<(i32, i32)> {
        let mut classification = None;
        for template in self.by_id.values().filter(|template| template.name == name) {
            let candidate = (template.func.parse::<i32>().unwrap_or(0), template.kind);
            if classification.is_some_and(|current| current != candidate) {
                return None;
            }
            classification = Some(candidate);
        }
        classification
    }

    pub fn source_classification(&self, skill: &SkillEntry) -> Option<(i32, i32)> {
        let template = self.template_for_entry(skill)?;
        Some((template.func.parse::<i32>().unwrap_or(0), template.kind))
    }

    #[cfg(test)]
    /// Recover whether the Windows skill's internal source name contains the
    /// `生活` path component used by `DeleteSpcSkill`.
    ///
    /// Durable web saves historically retained only the display name. Accept
    /// that legacy representation only when every matching selected-source
    /// template agrees; otherwise the caller must fail closed before deleting
    /// a skill or changing the player's profession.
    pub fn source_internal_name_is_life_by_name(&self, name: &str) -> Option<bool> {
        let mut is_life = None;
        for template in self.by_id.values().filter(|template| template.name == name) {
            let candidate = template.id.contains("生活");
            if is_life.is_some_and(|current| current != candidate) {
                return None;
            }
            is_life = Some(candidate);
        }
        is_life
    }

    pub fn source_internal_name_is_life(&self, skill: &SkillEntry) -> Option<bool> {
        self.template_for_entry(skill)
            .map(|template| template.id.contains("生活"))
    }
}

fn is_player_learnable_template(template: &SkillTemplate) -> bool {
    matches!(
        template.profession.as_str(),
        "释家" | "道家" | "儒家" | "生活"
    )
}

pub(crate) fn source_profession_matches(player: &PlayerState, template: &SkillTemplate) -> bool {
    match template.req_profession.as_str() {
        "" | "ANY" => true,
        "释家" => player.profession == xlqy3_shared::models::Profession::Buddhist,
        "道家" => player.profession == xlqy3_shared::models::Profession::Taoist,
        "儒家" => player.profession == xlqy3_shared::models::Profession::Scholar,
        _ => false,
    }
}

/// Source `TotalPoint` (GameMain.cpp:16084): rebuild `m_TotalPoint[kind - 1]`
/// from every learned skill with a positive school kind. Unknown templates are
/// skipped (they contribute nothing, as an unloaded `KsSkill` has kind zero).
pub fn refresh_source_total_points(player: &mut PlayerState, catalogue: &SkillCatalogue) {
    let mut totals = [0_i32; 4];
    for skill in &player.skills {
        let Some(template) = catalogue.template_for_entry(skill) else {
            continue;
        };
        if let Some(slot) = usize::try_from(template.kind)
            .ok()
            .and_then(|kind| kind.checked_sub(1))
            .and_then(|index| totals.get_mut(index))
        {
            *slot = slot.wrapping_add(paid_source_rank(template, skill.level));
        }
    }
    player.source_total_points = totals;
}

/// The free rank of the gathering skills (owner decision 2026-12-13): every
/// character mines, gathers and peels at rank 5 from the start.
pub(crate) const FREE_GATHERING_RANK: u8 = 5;

/// The free rank a 生活 skill holds (docs/new-character-starter-pack.md):
/// [`FREE_GATHERING_RANK`] for 采矿, 摘取 and 剥取, 1 for the crafting skills
/// and 捕捉 (user decisions 2026-11-19 and 2026-11-20). It was never bought
/// with a 生活点, so it is never refunded and never counts as spent.
pub(crate) fn free_life_skill_rank(skill_id: &str) -> u8 {
    match skill_id {
        "生活/挖矿" | "生活/采集" | "生活/剥取" => FREE_GATHERING_RANK,
        _ => 1,
    }
}

/// The ranks of `level` that were paid for with points. Remake divergence
/// (CHAR-02): the source `TotalPoint` counts every rank, but the remake gives
/// each 生活 skill its first ranks for free; counting them as spent would make the
/// `AddSpcExp` level-up gate (`m_LivePoint + m_TotalPoint[3] < m_Level`)
/// withhold 13 生活点 for life.
pub(crate) fn paid_source_rank(template: &SkillTemplate, level: u8) -> i32 {
    // Source function 19 (捕捉) / 20 (生活): every 生活-profession skill.
    if matches!(template.func.as_str(), "19" | "20") {
        i32::from(level.saturating_sub(free_life_skill_rank(&template.id)))
    } else {
        i32::from(level)
    }
}

/// Source `CheckSpcPoint` life-point correction (GameMain.cpp:18220-18224):
/// the allowance is the level, floored at the previous stages' cap, and a
/// character below it is raised to it. Uses the paid ranks only (CHAR-02), so
/// it restores the 生活点 that the free ranks withheld before that fix, and
/// gives back the points spent on ranks that became free (2026-12-13).
/// Idempotent: a second call never changes anything. Returns whether
/// `live_pts` changed.
pub(crate) fn restore_life_point_allowance(
    player: &mut PlayerState,
    catalogue: &SkillCatalogue,
) -> bool {
    const STAGE_FLOOR: [i32; 6] = [0, 60, 70, 80, 90, 100];
    refresh_source_total_points(player, catalogue);
    let floor = STAGE_FLOOR
        .get(player.asc_class as usize)
        .copied()
        .unwrap_or(STAGE_FLOOR[5]);
    let allowance = i32::from(player.level).max(floor);
    let spent = player.source_total_points[3];
    if player.live_pts.saturating_add(spent) < allowance {
        player.live_pts = allowance - spent;
        return true;
    }
    false
}

fn source_school_total(
    player: &PlayerState,
    catalogue: &SkillCatalogue,
    kind: i32,
) -> Result<i32, String> {
    if !(1..=4).contains(&kind) {
        return Err("Skill has invalid source school".into());
    }
    player.skills.iter().try_fold(0_i32, |total, skill| {
        let template = catalogue
            .template_for_entry(skill)
            .ok_or_else(|| format!("Unknown learned skill identity '{}'", skill.skill_id))?;
        Ok(if template.kind == kind {
            total.wrapping_add(i32::from(skill.level))
        } else {
            total
        })
    })
}

fn source_prerequisite_skill_is_learned(player: &PlayerState, name: &str, level: u8) -> bool {
    name.is_empty()
        || player
            .skills
            .iter()
            .any(|skill| skill.name == name && skill.level >= level)
}

fn source_life_required_exp(template: &SkillTemplate, level: u8) -> i32 {
    let level = i32::from(level);
    if template.func == "19" {
        50_i32.wrapping_mul(level).wrapping_mul(level)
    } else {
        let factor: i32 = if matches!(template.name.as_str(), "剥取" | "摘取" | "采矿") {
            100
        } else {
            50
        };
        factor
            .wrapping_mul(level.wrapping_add(1))
            .wrapping_mul(level.wrapping_add(1))
    }
}

#[cfg(test)]
#[path = "skills/proficiency_tests.rs"]
mod proficiency_tests;

#[path = "skills/effective_reach.rs"]
mod effective_reach;
pub(crate) use effective_reach::source_skill_effective_reach;

// ── Skill functions ─────────────────────────────────────────────────────────

/// Check if player can learn a skill; if so, add it to their skills list.
pub fn learn_skill(player: &mut PlayerState, template: &SkillTemplate) -> Result<(), String> {
    if !is_player_learnable_template(template) {
        return Err("Skill is not player-learnable".into());
    }
    if !source_profession_matches(player, template) {
        return Err("Profession requirement not met".into());
    }
    // Check if already learned.
    if player.skills.iter().any(|s| s.skill_id == template.id) {
        return Err("Already learned".into());
    }
    // `AddSpcSkill` equips the definition at level zero. Level, school-point,
    // numen, and prior-skill requirements belong to the first AddPoint.
    player.skills.push(SkillEntry {
        skill_id: template.id.clone(),
        name: template.name.clone(),
        level: 0,
        exp: 0,
        cooldown_ticks: 0,
    });

    Ok(())
}

/// Place or move one learned active skill in the source F1–F10 bar.
///
/// The returned identity is the skill displaced from the destination cell;
/// the Windows client keeps that value only in its local picked-skill cursor.
pub fn assign_quick_skill(
    player: &mut PlayerState,
    catalogue: &SkillCatalogue,
    skill_id: &str,
    slot: u8,
) -> Result<Option<String>, String> {
    let slot = usize::from(slot);
    if slot >= xlqy3_shared::models::QUICK_SKILL_SLOTS {
        return Err("Quick skill slot outside F1-F10".into());
    }
    let entry = player
        .skills
        .iter()
        .find(|entry| entry.skill_id == skill_id)
        .ok_or_else(|| "Quick skill is not learned".to_string())?;
    if entry.level == 0 {
        return Err("Level-zero skill cannot enter quick bar".into());
    }
    let template = catalogue
        .template_for_entry(entry)
        .ok_or_else(|| "Unknown quick skill identity".to_string())?;
    let function = source_skill_function(template)
        .ok_or_else(|| "Unsupported quick skill function".to_string())?;
    // GameClient Status.cpp:474-477 rejects a dropped FUNC_BASIC skill with
    // its own quick-bar wording, not the skill-window cast wording.
    if function == SourceSkillFunction::Passive {
        return Err("Passive skill cannot enter quick bar".into());
    }
    if let Some(reason) = function.active_cast_rejection() {
        return Err(reason.into());
    }

    if player.quick_skill_ids[slot] == skill_id {
        return Ok(None);
    }
    let displaced = std::mem::take(&mut player.quick_skill_ids[slot]);
    for existing in &mut player.quick_skill_ids {
        if existing == skill_id {
            existing.clear();
        }
    }
    player.quick_skill_ids[slot] = skill_id.to_string();
    Ok((!displaced.is_empty()).then_some(displaced))
}

/// Remove a picked quick skill by identity, matching `RecvPickSkill`.
pub fn clear_quick_skill(player: &mut PlayerState, skill_id: &str) -> Result<bool, String> {
    if skill_id.is_empty() {
        return Err("Missing quick skill identity".into());
    }
    let mut changed = false;
    for existing in &mut player.quick_skill_ids {
        if existing == skill_id {
            existing.clear();
            changed = true;
        }
    }
    Ok(changed)
}

/// Upgrade a skill the player already has.
pub fn upgrade_skill(
    player: &mut PlayerState,
    catalogue: &SkillCatalogue,
    template: &SkillTemplate,
) -> Result<u8, String> {
    let idx = player
        .skills
        .iter()
        .position(|s| s.skill_id == template.id)
        .ok_or_else(|| "Skill not learned".to_string())?;
    if !source_profession_matches(player, template) {
        return Err("Profession requirement not met".into());
    }
    let current_level = player.skills[idx].level;
    if current_level >= template.max_level {
        return Err("Already max level".into());
    }

    let is_life = matches!(template.func.as_str(), "19" | "20");
    let (req_level, req_school_points, req_numen, req_skill, req_skill_level) = if is_life {
        (
            template.runtime_base.req_level,
            template.runtime_base.fight_point_cost,
            template.runtime_base.req_numen,
            template.runtime_base.req_skill.as_str(),
            template.runtime_base.req_skill_level,
        )
    } else if current_level == 0 {
        (
            template.unlock.req_level,
            template.unlock.fight_point_cost,
            template.unlock.req_numen,
            template.unlock.req_skill.as_str(),
            template.unlock.req_skill_level,
        )
    } else {
        let current = template
            .levels
            .get(usize::from(current_level - 1))
            .ok_or_else(|| "Missing current source level".to_string())?;
        (
            current.req_level,
            current.fight_point_cost,
            current.req_numen,
            current.req_skill.as_str(),
            current.req_skill_level,
        )
    };

    if player.level < req_level {
        return Err(format!("Need level {req_level}"));
    }
    if source_school_total(player, catalogue, template.kind)? < req_school_points {
        return Err(format!("Need {req_school_points} school points"));
    }
    if player.numen < req_numen {
        return Err(format!("Need {req_numen} numen"));
    }
    if !source_prerequisite_skill_is_learned(player, req_skill, req_skill_level) {
        return Err(format!("Need level {req_skill_level} {req_skill}"));
    }
    if is_life {
        if player.live_pts <= 0 {
            return Err("Need a life skill point".into());
        }
        let required_exp = source_life_required_exp(template, current_level);
        if player.skills[idx].exp < required_exp {
            return Err(format!("Need {required_exp} proficiency"));
        }
        player.live_pts -= 1;
        player.skills[idx].exp = 0;
    } else {
        if player.fight_pts <= 0 {
            return Err("Need a combat skill point".into());
        }
        player.fight_pts -= 1;
    }
    player.skills[idx].level += 1;
    let new_level = player.skills[idx].level;
    Ok(new_level)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CastShortage {
    Mana,
    Thew,
    Life,
    Dander,
    Item,
}

/// Preserve the selected server's pre-cast resource gate.
///
/// `RecvSpcMagic` checks all four pools before target dispatch even while
/// `EFFECT_NO_EXPEND` is active. Numen is a learning/progression field in the
/// selected skill rows and is not part of this cast gate.
pub(crate) fn source_cast_resources_available(player: &PlayerState, level: &SkillLevel) -> bool {
    source_cast_shortage(player, level).is_none()
}

pub(crate) fn source_cast_shortage(player: &PlayerState, level: &SkillLevel) -> Option<CastShortage> {
    if player.mana < level.costs.mana {
        Some(CastShortage::Mana)
    } else if player.thew < level.costs.thew {
        Some(CastShortage::Thew)
    } else if player.life < level.costs.life {
        Some(CastShortage::Life)
    } else if player.dander < level.costs.dander {
        Some(CastShortage::Dander)
    } else {
        None
    }
}

/// Apply the immediate no-ready-time cost branch after a cast is accepted.
///
/// The source still validates the pools when no-expenditure is active, but
/// skips every subtraction. Resource helpers retain the original clamp rules;
/// an exact life-cost match may leave zero life without inventing a death
/// transition.
pub(crate) fn consume_source_cast_resources_with_maxima(
    player: &mut PlayerState,
    level: &SkillLevel,
    maxima: [i32; 4],
) {
    if player.effects.timers[crate::effects::TIMER_NO_EXPEND] > 0 {
        return;
    }
    player.thew = crate::effects::source_add_resource(player.thew, -level.costs.thew, maxima[1]);
    player.mana = crate::effects::source_add_resource(player.mana, -level.costs.mana, maxima[2]);
    player.life = crate::effects::source_add_resource(player.life, -level.costs.life, maxima[0]);
    player.dander =
        crate::effects::source_add_resource(player.dander, -level.costs.dander, maxima[3]);
}

#[cfg(test)]
pub(crate) fn consume_source_cast_resources(player: &mut PlayerState, level: &SkillLevel) {
    consume_source_cast_resources_with_maxima(
        player,
        level,
        [
            player.life_max,
            player.thew_max,
            player.mana_max,
            player.dander_max,
        ],
    );
}

// ── Tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn make_attack_skill() -> SkillTemplate {
        SkillTemplate {
            id: "test/001".into(),
            name: "烈火术".into(),
            description: "".into(),
            profession: "释家".into(),
            school: "密宗".into(),
            func: "3".into(),
            func_name: "ATTACK".into(),
            kind: 1,
            target: "ENEMY".into(),
            target_code: "1".into(),
            wu_xing: "FIRE".into(),
            req_profession: "".into(),
            max_level: 3,
            damage_cap: 1,
            damage_hits: 1,
            attack_range: 100,
            move_code: 10,
            move_type: "SINGLE_TRACE".into(),
            direction: 1,
            position: 0,
            follow: 0,
            cast_action: 0,
            appendable: 0,
            unlock: SkillUnlock {
                req_level: 1,
                ..Default::default()
            },
            runtime_base: SkillLevel::default(),
            levels: vec![
                SkillLevel {
                    req_level: 1,
                    fight_point_cost: 0,
                    req_numen: 0,
                    req_skill: String::new(),
                    req_skill_level: 0,
                    req_item: String::new(),
                    percent: 0,
                    wu_xing_code: 0,
                    summon: 0,
                    appendable: 0,
                    costs: SkillCosts {
                        mana: 10,
                        ..Default::default()
                    },
                    attack: Some(SkillAttack {
                        phys: 0,
                        magic: -50,
                        fire: 20,
                        ..Default::default()
                    }),
                    defend: None,
                    stat_bonus: SkillStatBonus::default(),
                    timing: SkillTiming {
                        cooldown: 25,
                        ..Default::default()
                    },
                    effects: HashMap::new(),
                },
                SkillLevel {
                    req_level: 10,
                    fight_point_cost: 0,
                    req_numen: 0,
                    req_skill: String::new(),
                    req_skill_level: 0,
                    req_item: String::new(),
                    percent: 0,
                    wu_xing_code: 0,
                    summon: 0,
                    appendable: 0,
                    costs: SkillCosts {
                        mana: 20,
                        ..Default::default()
                    },
                    attack: Some(SkillAttack {
                        phys: 0,
                        magic: -100,
                        fire: 40,
                        ..Default::default()
                    }),
                    defend: None,
                    stat_bonus: SkillStatBonus::default(),
                    timing: SkillTiming {
                        cooldown: 20,
                        ..Default::default()
                    },
                    effects: HashMap::new(),
                },
                SkillLevel {
                    req_level: 20,
                    fight_point_cost: 0,
                    req_numen: 0,
                    req_skill: String::new(),
                    req_skill_level: 0,
                    req_item: String::new(),
                    percent: 0,
                    wu_xing_code: 0,
                    summon: 0,
                    appendable: 0,
                    costs: SkillCosts {
                        mana: 30,
                        ..Default::default()
                    },
                    attack: Some(SkillAttack {
                        phys: 0,
                        magic: -150,
                        fire: 60,
                        ..Default::default()
                    }),
                    defend: None,
                    stat_bonus: SkillStatBonus::default(),
                    timing: SkillTiming {
                        cooldown: 15,
                        ..Default::default()
                    },
                    effects: HashMap::new(),
                },
            ],
            anim_timing: SkillAnimationTiming::default(),
            semantic: SkillSemantic::default(),
        }
    }

    fn make_player() -> PlayerState {
        let mut p = PlayerState::default();
        p.profession = xlqy3_shared::models::Profession::Buddhist;
        p.level = 5;
        p.fight_pts = 10;
        p.mana = 100;
        p.mana_max = 100;
        p.phys_atk = 20;
        p.accuracy = 10;
        p
    }

    fn catalogue_with(template: &SkillTemplate) -> SkillCatalogue {
        let mut catalogue = SkillCatalogue::default();
        catalogue
            .by_id
            .insert(template.id.clone(), template.clone());
        catalogue
    }

    fn learn_first_level(player: &mut PlayerState, template: &SkillTemplate) {
        learn_skill(player, template).expect("learn level-zero skill");
        upgrade_skill(player, &catalogue_with(template), template).expect("buy first skill level");
    }

    #[test]
    fn a_target_clear_of_the_step_is_ruled_out_only_when_no_unit_reaches_it() {
        // Arrange: every ray of 移动 4, a few steps and a grid of targets
        let (actor_x, actor_y, speed, range) = (500_u16, 400_u16, 16, 40);
        let mut hits = 0;
        for ray in 0..32_u16 {
            for step in [2_u16, 5, 20] {
                let vector =
                    source_projectile_step_vector(4, ray, actor_x, actor_y, 600, 400).unwrap();
                for (dx, dy) in (0..900)
                    .step_by(37)
                    .flat_map(|x| (0..800).step_by(29).map(move |y| (x, y)))
                {
                    // Act
                    let hit = source_projectile_step_hit_point(
                        4,
                        ray,
                        step,
                        step + 2,
                        actor_x,
                        actor_y,
                        600,
                        400,
                        speed,
                        range,
                        dx,
                        dy,
                    );

                    // Assert
                    let every_unit =
                        (i32::from(step) * speed..i32::from(step + 2) * speed).any(|unit| {
                            let (x, y) = source_projectile_position(vector, unit);
                            source_area_rect_contains(x, y, dx, dy, range)
                        });
                    assert_eq!(
                        hit.is_some(),
                        every_unit,
                        "ray {ray} step {step} at {dx},{dy}"
                    );
                    hits += usize::from(hit.is_some());
                }
            }
        }
        assert!(hits > 100, "{hits}");
    }

    #[test]
    fn learn_adds_skill() {
        let mut p = make_player();
        let t = make_attack_skill();
        assert!(learn_skill(&mut p, &t).is_ok());
        assert_eq!(p.skills.len(), 1);
        assert_eq!(p.skills[0].skill_id, "test/001");
        assert_eq!(p.skills[0].name, "烈火术");
        assert_eq!(p.skills[0].level, 0);
        assert_eq!(p.fight_pts, 10);
    }

    #[test]
    fn learn_duplicate_fails() {
        let mut p = make_player();
        let t = make_attack_skill();
        learn_skill(&mut p, &t).unwrap();
        assert!(learn_skill(&mut p, &t).is_err());
    }

    #[test]
    fn passive_skill_dropped_on_the_quick_bar_uses_the_quick_bar_reason() {
        // Arrange
        let mut player = make_player();
        let mut passive = make_attack_skill();
        passive.func = "0".into();
        let catalogue = catalogue_with(&passive);
        learn_skill(&mut player, &passive).expect("learn passive skill");
        player.skills[0].level = 1;

        // Act
        let outcome = assign_quick_skill(&mut player, &catalogue, &passive.id, 0);

        // Assert: GameClient Status.cpp:474-477.
        assert_eq!(outcome, Err("Passive skill cannot enter quick bar".into()));
        assert!(player.quick_skill_ids[0].is_empty());
    }

    #[test]
    fn quick_skill_assignment_reproduces_move_replace_and_pick_semantics() {
        let mut player = make_player();
        let first = make_attack_skill();
        let mut second = make_attack_skill();
        second.id = "test/002".into();
        second.name = "寒冰术".into();
        let mut catalogue = catalogue_with(&first);
        catalogue.by_id.insert(second.id.clone(), second.clone());
        learn_skill(&mut player, &first).expect("learn first active skill");
        learn_skill(&mut player, &second).expect("learn second active skill");
        player.skills[0].level = 1;
        player.skills[1].level = 1;

        assert_eq!(
            assign_quick_skill(&mut player, &catalogue, &first.id, 0),
            Ok(None),
        );
        assert_eq!(player.quick_skill_ids[0], first.id);
        assert_eq!(
            assign_quick_skill(&mut player, &catalogue, &first.id, 4),
            Ok(None),
        );
        assert!(player.quick_skill_ids[0].is_empty());
        assert_eq!(player.quick_skill_ids[4], first.id);

        assign_quick_skill(&mut player, &catalogue, &second.id, 7)
            .expect("assign second active skill");
        assert_eq!(
            assign_quick_skill(&mut player, &catalogue, &first.id, 7),
            Ok(Some(second.id.clone())),
        );
        assert!(player.quick_skill_ids[4].is_empty());
        assert_eq!(player.quick_skill_ids[7], first.id);

        assert!(clear_quick_skill(&mut player, &first.id).unwrap());
        assert!(player.quick_skill_ids.iter().all(String::is_empty));
        assert!(!clear_quick_skill(&mut player, &first.id).unwrap());
        assert!(clear_quick_skill(&mut player, "").is_err());
    }

    #[test]
    fn quick_skill_validation_rejects_invalid_cells_without_repairing_saves() {
        let mut player = make_player();
        let active = make_attack_skill();
        let mut passive = make_attack_skill();
        passive.id = "test/passive".into();
        passive.name = "被动心法".into();
        passive.func = "0".into();
        passive.func_name = "PASSIVE".into();
        let mut life = make_attack_skill();
        life.id = "test/life".into();
        life.name = "制药".into();
        life.profession = "生活".into();
        life.func = "20".into();
        life.func_name = "LIFE".into();
        let mut catalogue = catalogue_with(&active);
        catalogue.by_id.insert(passive.id.clone(), passive.clone());
        catalogue.by_id.insert(life.id.clone(), life.clone());

        learn_skill(&mut player, &active).expect("install level-zero active skill");
        assert!(assign_quick_skill(&mut player, &catalogue, &active.id, 0).is_err());
        assert!(assign_quick_skill(&mut player, &catalogue, &active.id, 10).is_err());
        assert!(assign_quick_skill(&mut player, &catalogue, "missing", 0).is_err());

        player.quick_skill_ids[0] = active.id.clone();
        catalogue
            .normalize_player_quick_skills(&player)
            .expect("a reset may retain a level-zero active quick skill");
        player.quick_skill_ids[1] = active.id.clone();
        assert!(catalogue.normalize_player_quick_skills(&player).is_err());
        player.quick_skill_ids[1].clear();

        player.skills.push(SkillEntry {
            skill_id: passive.id.clone(),
            name: passive.name.clone(),
            level: 1,
            exp: 0,
            cooldown_ticks: 0,
        });
        player.quick_skill_ids[0] = passive.id.clone();
        assert!(catalogue.normalize_player_quick_skills(&player).is_err());
        assert!(assign_quick_skill(&mut player, &catalogue, &passive.id, 0).is_err());

        player.skills.push(SkillEntry {
            skill_id: life.id.clone(),
            name: life.name.clone(),
            level: 1,
            exp: 0,
            cooldown_ticks: 0,
        });
        assert!(assign_quick_skill(&mut player, &catalogue, &life.id, 0).is_err());
    }

    #[test]
    fn source_cast_cost_gate_and_no_expend_keep_the_windows_order() {
        let mut player = make_player();
        player.life = 7;
        player.life_max = 20;
        player.thew = 6;
        player.thew_max = 20;
        player.dander = 5;
        player.dander_max = 20;
        let level = SkillLevel {
            costs: SkillCosts {
                mana: 10,
                thew: 6,
                life: 7,
                dander: 5,
                numen: 999,
            },
            ..Default::default()
        };

        assert!(source_cast_resources_available(&player, &level));
        consume_source_cast_resources(&mut player, &level);
        assert_eq!(
            (player.life, player.thew, player.mana, player.dander),
            (0, 0, 90, 0),
        );
        assert!(!player.dead, "cast costs do not invent a death transition");

        player.life = 7;
        player.thew = 6;
        player.mana = 100;
        player.dander = 5;
        player.effects.timers[crate::effects::TIMER_NO_EXPEND] = 1;
        assert!(source_cast_resources_available(&player, &level));
        consume_source_cast_resources(&mut player, &level);
        assert_eq!(
            (player.life, player.thew, player.mana, player.dander),
            (7, 6, 100, 5),
        );

        for (pools, shortage) in [
            ([10, 5, 7, 5], CastShortage::Thew),
            ([10, 6, 6, 5], CastShortage::Life),
            ([10, 6, 7, 4], CastShortage::Dander),
            ([9, 6, 7, 5], CastShortage::Mana),
        ] {
            [player.mana, player.thew, player.life, player.dander] = pools;
            assert_eq!(source_cast_shortage(&player, &level), Some(shortage));
        }
        assert!(
            !source_cast_resources_available(&player, &level),
            "no-expenditure still requires the pre-cast pools",
        );
    }

    #[test]
    fn source_cast_costs_preserve_resources_above_the_raw_equipment_checkpoint() {
        let mut player = make_player();
        player.life = 150;
        player.life_max = 100;
        player.thew = 140;
        player.thew_max = 100;
        player.mana = 180;
        player.mana_max = 100;
        player.dander = 160;
        player.dander_max = 100;
        let level = SkillLevel {
            costs: SkillCosts {
                life: 10,
                thew: 11,
                mana: 12,
                dander: 13,
                ..SkillCosts::default()
            },
            ..SkillLevel::default()
        };

        consume_source_cast_resources_with_maxima(&mut player, &level, [300, 300, 300, 300]);
        assert_eq!(
            (player.life, player.thew, player.mana, player.dander),
            (140, 129, 168, 147),
            "negative cast costs must not clamp a passive-extended pool back to raw maxima",
        );
        assert_eq!(
            (
                player.life_max,
                player.thew_max,
                player.mana_max,
                player.dander_max,
            ),
            (100, 100, 100, 100),
        );
    }

    #[test]
    fn source_skill_geometry_keeps_every_inclusive_windows_boundary() {
        assert!(source_magic_target_in_range(1_000, 1_000, 1_400, 1_300));
        assert!(!source_magic_target_in_range(1_000, 1_000, 1_401, 1_300));
        assert!(!source_magic_target_in_range(1_000, 1_000, 1_400, 1_301));

        assert!(source_magic_destination_contains(
            1_000, 1_000, 1_260, 1_160,
        ));
        assert!(!source_magic_destination_contains(
            1_000, 1_000, 1_261, 1_160,
        ));
        assert!(!source_magic_destination_contains(
            1_000, 1_000, 1_260, 1_161,
        ));

        assert!(source_teleport_in_range(1_000, 1_000, 1_640, 1_480));
        assert!(!source_teleport_in_range(1_000, 1_000, 1_641, 1_480));
        assert!(!source_teleport_in_range(1_000, 1_000, 1_640, 1_481));

        assert!(source_lock_region_in_range(1_000, 1_000, 1_000, 1_064));
        assert!(!source_lock_region_in_range(1_000, 1_000, 1_000, 1_065,));
        assert!(source_lock_region_in_range(1_000, 1_000, 1_128, 1_000));
        assert!(!source_lock_region_in_range(1_000, 1_000, 1_129, 1_000,));
    }

    #[test]
    fn source_projectile_deadline_uses_25_hz_speed_and_distance() {
        let level = SkillLevel {
            timing: SkillTiming {
                max_distance: 800,
                projectile_speed: 16,
                ..Default::default()
            },
            ..Default::default()
        };
        assert_eq!(
            source_projectile_delay(&level, 1_000, 1_000, 1_096, 1_000),
            Duration::from_millis(240),
        );

        let source_default = SkillLevel {
            timing: SkillTiming {
                projectile_speed: 8,
                ..Default::default()
            },
            ..Default::default()
        };
        assert_eq!(
            source_projectile_delay(&source_default, 1_000, 1_000, 3_000, 1_000),
            Duration::from_secs(3),
            "zero source distance deletes the object after 75 frames",
        );
    }

    /// 天默人间: 运动 4, 速度 16, 距离 400, imageless SEND (3 activations).
    fn circle_fly_schedule() -> Vec<SourceImpactScheduleEntry> {
        let level = SkillLevel {
            timing: SkillTiming {
                max_distance: 400,
                projectile_speed: 16,
                ..Default::default()
            },
            ..Default::default()
        };
        source_impact_schedule(
            4,
            1,
            &level,
            &SkillAnimationTiming::default(),
            1_000,
            1_000,
            1_000,
            1_000,
        )
    }

    #[test]
    fn circle_ray_hits_a_target_at_distance_d_at_the_source_activation() {
        // Arrange: ray 24 is due east (iCos 1024, iSin 0); a target 170 px
        // away is first inside the 8 px rect at Dt = 162, in action
        // a = 162 / 16 = 10, i.e. activation send (3) + a - 3 = 10 -> 400 ms.
        let schedule = circle_fly_schedule();
        let (target_x, target_y) = (1_170, 1_000);

        // Act
        let first_hit = schedule
            .iter()
            .filter(|entry| entry.geometry_phase == 24)
            .find_map(|entry| {
                source_projectile_step_hit_point(
                    4,
                    24,
                    entry.projectile_begin,
                    entry.projectile_end,
                    1_000,
                    1_000,
                    1_000,
                    1_000,
                    16,
                    8,
                    target_x,
                    target_y,
                )
                .map(|point| (entry.projectile_begin, entry.delay, point))
            });

        // Assert
        assert_eq!(
            first_hit,
            Some((10, Duration::from_millis(400), (1_162, 1_000)))
        );
    }

    #[test]
    fn circle_ray_that_hits_nothing_completes_at_the_source_distance() {
        // Arrange / Act: OnMove deletes once m_Action passes 400 / 16 = 25.
        let last = circle_fly_schedule()
            .into_iter()
            .filter(|entry| entry.geometry_phase == 0)
            .last()
            .unwrap();

        // Assert: activation 3 + 25 - 3 = 25.
        assert!(last.completes_object);
        assert_eq!(last.projectile_begin, 25);
        assert_eq!(last.delay, Duration::from_millis(1_000));
    }

    #[test]
    fn sector_parallel_and_delayed_flights_collide_per_ray_per_activation() {
        // Arrange
        let level = SkillLevel {
            timing: SkillTiming {
                max_distance: 400,
                projectile_speed: 16,
                ..Default::default()
            },
            ..Default::default()
        };
        let animation = SkillAnimationTiming::default();
        let schedule =
            |code| source_impact_schedule(code, 1, &level, &animation, 900, 900, 1_900, 900);

        // Act
        let (parallel, sector, delayed) = (schedule(2), schedule(3), schedule(5));

        // Assert: 3 SEND + 22 MOVE activations per object.
        assert_eq!(
            (parallel.len(), sector.len(), delayed.len()),
            (7 * 25, 8 * 25, 3 * 25)
        );
        assert_eq!(delayed[25].delay, Duration::from_millis(440));
        // A parallel ray starts from its own shifted origin (phase 0 = i -3).
        assert_eq!(
            source_projectile_step_startpoint(2, 0, 2, 900, 900, 1_900, 900, 16),
            Some((932, 948))
        );
    }

    #[test]
    fn source_multi_object_schedule_keeps_selected_frame_staggering() {
        let projectile = SkillLevel {
            timing: SkillTiming {
                max_distance: 800,
                projectile_speed: 16,
                ..Default::default()
            },
            ..Default::default()
        };
        let animation = SkillAnimationTiming::default();
        let trace =
            source_impact_schedule(11, 1, &projectile, &animation, 1_000, 1_000, 1_096, 1_000);
        assert_eq!(trace.len(), 150);
        assert_eq!(
            trace[0],
            SourceImpactScheduleEntry {
                geometry_phase: 0,
                geometry_step: 1,
                projectile_begin: 2,
                projectile_end: 4,
                timer_carry: 0,
                completes_object: false,
                delay: Duration::from_millis(40),
            }
        );
        assert_eq!(
            (
                trace[1].projectile_begin,
                trace[1].projectile_end,
                trace[1].timer_carry,
            ),
            (2, 4, 1),
        );
        assert_eq!(
            (
                trace[3].projectile_begin,
                trace[3].projectile_end,
                trace[3].timer_carry,
            ),
            (4, 5, 0),
        );
        assert_eq!(trace[5].delay, Duration::from_millis(240));
        assert_eq!(trace[50].geometry_phase, 1);
        assert_eq!(trace[50].geometry_step, 1);
        assert_eq!(trace[50].delay, Duration::from_millis(240));
        assert_eq!(trace[100].geometry_phase, 2);
        assert_eq!(trace[100].delay, Duration::from_millis(440));
        assert!(trace[49].completes_object);
        assert!(trace[99].completes_object);
        assert!(trace[149].completes_object);

        // The raw string "0" advances after two activations; a missing value
        // defaults to interval 1 and advances after three. This changes both
        // the SEND/MOVE boundary and the absolute retirement tick.
        let zero_interval = SkillAnimationTiming {
            cast_time: "0".into(),
            fly_time: "0".into(),
            ..Default::default()
        };
        let fast_trace = source_impact_schedule(
            11,
            1,
            &projectile,
            &zero_interval,
            1_000,
            1_000,
            1_096,
            1_000,
        );
        assert_eq!(fast_trace.len(), 147);
        assert_eq!(
            (
                fast_trace[1].projectile_begin,
                fast_trace[1].projectile_end,
                fast_trace[1].timer_carry,
            ),
            (2, 4, 1),
        );
        assert_eq!(
            (
                fast_trace[2].projectile_begin,
                fast_trace[2].projectile_end,
                fast_trace[2].timer_carry,
            ),
            (4, 5, 0),
        );
        assert_eq!(fast_trace[48].delay, Duration::from_millis(1_960));
        assert_eq!(fast_trace[49].geometry_phase, 1);
        assert_eq!(fast_trace[49].delay, Duration::from_millis(240));

        let fixed = SkillLevel::default();
        let random = source_impact_schedule(19, 1, &fixed, &animation, 0, 0, 0, 0);
        assert_eq!(random.len(), 6);
        assert_eq!(random[0].delay, Duration::ZERO);
        assert_eq!(random[5].delay, Duration::from_secs(1));
        let line = source_impact_schedule(24, 1, &fixed, &animation, 0, 0, 0, 0);
        assert_eq!(line.len(), 10);
        assert_eq!(line[9].delay, Duration::from_millis(360));

        let firewall = SkillLevel {
            timing: SkillTiming {
                duration: 1,
                ..Default::default()
            },
            ..Default::default()
        };
        let wall = source_impact_schedule(27, 1, &firewall, &animation, 0, 0, 0, 0);
        assert_eq!(wall.len(), 18);
        assert_eq!(wall[0].delay, Duration::from_millis(160));
        assert_eq!(wall[4].delay, Duration::ZERO);
        assert_eq!(wall[13].delay, Duration::from_millis(520));

        let falling = SkillLevel {
            timing: SkillTiming {
                projectile_speed: 50,
                ..Default::default()
            },
            ..Default::default()
        };
        assert_eq!(
            source_impact_schedule(14, 1, &falling, &animation, 0, 0, 0, 0)[0].delay,
            Duration::from_millis(280),
        );
    }

    #[test]
    fn falling_release_objects_match_selected_client_count_height_and_stagger() {
        let vertical = source_visual_release_objects(14, 900, 900, 1_200, 1_100, 0, 0x5eed);
        assert_eq!(vertical.len(), 1);
        assert_eq!(vertical[0].geometry_phase, 0);
        assert_eq!((vertical[0].origin_x, vertical[0].origin_y), (1_200, 750));
        assert_eq!(
            (vertical[0].destination_x, vertical[0].destination_y),
            (1_200, 1_100)
        );
        assert_eq!(vertical[0].launch_delay, Duration::ZERO);

        let multi_trace = source_visual_release_objects(11, 900, 900, 1_200, 1_100, 0, 0x5eed);
        assert_eq!(multi_trace.len(), 3);
        assert_eq!(multi_trace[0].launch_delay, Duration::ZERO);
        assert_eq!(multi_trace[2].launch_delay, Duration::from_millis(400));
        assert!(multi_trace
            .iter()
            .all(|object| (object.origin_x, object.origin_y) == (900, 900)));

        let random_slope = source_visual_release_objects(21, 900, 900, 1_200, 1_100, 0, 0x5eed);
        assert_eq!(random_slope.len(), 6);
        assert_eq!(random_slope[0].geometry_phase, 0);
        assert_eq!(random_slope[5].geometry_phase, 5);
        assert_eq!(random_slope[0].launch_delay, Duration::ZERO);
        assert_eq!(random_slope[5].launch_delay, Duration::from_millis(1_000));
        for object in random_slope {
            assert_eq!(object.origin_x, object.destination_x.saturating_add(350));
            assert_eq!(object.origin_y.saturating_add(350), object.destination_y);
        }
    }

    #[test]
    fn circle_flight_releases_one_object_per_source_ray() {
        // Arrange: 天默人间 is 运动 4, KmMagicList::OnFlyCircle builds 32 rays.
        let (actor_x, actor_y) = (900, 900);

        // Act
        let objects = source_visual_release_objects(4, actor_x, actor_y, 1_200, 1_100, 0, 0x5eed);

        // Assert
        assert_eq!(objects.len(), 32);
        assert!(objects
            .iter()
            .enumerate()
            .all(
                |(phase, object)| usize::from(object.geometry_phase) == phase
                    && (object.origin_x, object.origin_y) == (actor_x, actor_y)
                    && object.launch_delay == Duration::ZERO
            ));
    }

    #[test]
    fn sector_parallel_and_delayed_flights_release_every_source_object() {
        // Arrange
        let release =
            |move_code| source_visual_release_objects(move_code, 900, 900, 1_900, 900, 0, 1);

        // Act
        let (parallel, sector, delayed) = (release(2), release(3), release(5));

        // Assert
        assert_eq!((parallel.len(), sector.len(), delayed.len()), (7, 8, 3));
        // Casting east (ray 1024, 0): OnFlyParallelLine shifts Y by -i * 16.
        assert_eq!((parallel[0].origin_x, parallel[0].origin_y), (900, 948));
        assert_eq!(
            (parallel[0].destination_x, parallel[0].destination_y),
            (1_900, 948)
        );
        assert_eq!(delayed[2].launch_delay, source_magic_frame_delay(20));
    }

    fn blow_point(
        move_code: i32,
        source_directions: i32,
        direction: u8,
        victim: Option<(u16, u16)>,
    ) -> (u16, u16) {
        source_blow_point(
            move_code,
            source_directions,
            1,
            20,
            0,
            1_000,
            1_000,
            1_200,
            1_000,
            direction,
            0x5eed,
            victim,
        )
    }

    #[test]
    fn fixed_and_flying_blows_ignore_the_source_ground_offset() {
        // Arrange
        let codes = [16, 10];

        // Act
        let points = codes.map(|code| blow_point(code, 1, 0, None));

        // Assert: MAGIC_FIXED and OnMove never add m_Pos.
        assert_eq!(points, [(1_200, 1_000), (1_200, 1_000)]);
    }

    #[test]
    fn owner_lock_wall_and_vertical_fall_blows_add_the_ground_offset() {
        // Arrange
        let victim = Some((1_150, 990));

        // Act
        let owner_victim = blow_point(0, 1, 0, victim);
        let owner_caster = blow_point(0, 1, 0, None);
        let region_owner = blow_point(17, 1, 0, victim);
        let lock = blow_point(12, 1, 0, victim);
        let lock_without_victim = blow_point(12, 1, 0, None);
        let fall = blow_point(14, 1, 0, None);
        let wall = blow_point(26, 1, 0, None);

        // Assert
        assert_eq!(owner_victim, (1_150, 1_006));
        assert_eq!(owner_caster, (1_000, 1_016));
        assert_eq!(region_owner, (1_000, 1_016));
        assert_eq!(lock, (1_150, 1_006));
        assert_eq!(lock_without_victim, (1_200, 1_000));
        assert_eq!(fall, (1_200, 1_016));
        assert_eq!(wall, (1_000 + 200 - 4 * 32, 1_016));
    }

    #[test]
    fn sloped_fall_blows_short_of_the_landing_by_the_overshot_height() {
        // Arrange: speed 20 reaches m_Z = -10 after 18 activations.
        let code = 15;

        // Act
        let point = blow_point(code, 1, 0, None);

        // Assert
        assert_eq!(point, (1_190, 1_016));
    }

    #[test]
    fn eight_direction_owner_and_sector_blows_use_source_offsets() {
        // Arrange: FlyDir[2] = 8 -> (iCos[8], iSin[8]) = (-1024, 0).
        let west = 2;

        // Act
        let owner = blow_point(0, 8, west, Some((1_150, 990)));
        let sector = blow_point(29, 8, 0, None);
        let sector_one_direction = blow_point(29, 1, 0, None);

        // Assert
        assert_eq!(owner, (990, 1_000));
        assert_eq!(sector, (1_032, 1_000));
        assert_eq!(sector_one_direction, (1_000, 1_016));
    }

    #[test]
    fn raw_source_movement_codes_select_their_own_authoritative_shapes() {
        let contains =
            |move_code: i32, destination: (u16, u16), direction: u8, target: (u16, u16)| {
                source_movement_contains(
                    move_code,
                    1_000,
                    1_000,
                    destination.0,
                    destination.1,
                    direction,
                    0x5eed,
                    16,
                    320,
                    target.0,
                    target.1,
                )
            };

        assert!(contains(16, (1_200, 1_100), 0, (1_216, 1_108)));
        assert!(!contains(16, (1_200, 1_100), 0, (1_217, 1_108)));
        assert!(contains(17, (1_200, 1_100), 0, (1_016, 1_008)));
        assert!(!contains(17, (1_200, 1_100), 0, (1_200, 1_100)));

        assert!(contains(24, (1_320, 1_000), 6, (1_100, 1_000)));
        assert!(!contains(24, (1_320, 1_000), 6, (1_100, 1_009)));
        assert!(contains(25, (1_320, 1_000), 6, (1_022, 989)));
        assert!(contains(27, (1_200, 1_100), 0, (1_328, 1_100)));
        assert!(!contains(27, (1_200, 1_100), 0, (1_200, 1_109)));

        assert!(contains(29, (1_320, 1_000), 6, (1_100, 1_000)));
        assert!(!contains(29, (1_320, 1_000), 6, (900, 1_000)));
        assert!(contains(4, (1_320, 1_000), 6, (1_100, 1_000)));
        assert!(!contains(4, (1_320, 1_000), 6, (1_400, 1_000)));
        assert!(!contains(999, (1_200, 1_100), 0, (1_200, 1_100)));

        let random_center = source_random_region_centers(1_200, 1_100, 0x5eed)[0];
        assert_eq!(
            source_movement_phase_center(17, 0, 1_000, 1_000, 1_200, 1_100, 0, 0x5eed),
            (1_000, 1_000),
        );
        assert_eq!(
            source_movement_phase_center(19, 0, 1_000, 1_000, 1_200, 1_100, 0, 0x5eed),
            (
                u16::try_from(random_center.0).unwrap(),
                u16::try_from(random_center.1).unwrap(),
            ),
        );
        assert_eq!(
            source_movement_phase_center(24, 0, 1_000, 1_000, 1_320, 1_000, 6, 0x5eed),
            (1_032, 1_000),
        );
        assert_eq!(
            source_movement_phase_center(27, 8, 1_000, 1_000, 1_200, 1_100, 0, 0x5eed),
            (1_328, 1_100),
        );
        assert!(source_movement_contains(
            19,
            1_000,
            1_000,
            1_200,
            1_100,
            0,
            0x5eed,
            16,
            0,
            u16::try_from(random_center.0).unwrap(),
            u16::try_from(random_center.1).unwrap(),
        ));
        assert!(source_movement_phase_contains(
            19,
            0,
            1_000,
            1_000,
            1_200,
            1_100,
            0,
            0x5eed,
            16,
            0,
            u16::try_from(random_center.0).unwrap(),
            u16::try_from(random_center.1).unwrap(),
        ));

        assert!(!source_projectile_step_contains(
            4, 24, 1, 2, 1_000, 1_000, 1_000, 1_000, 16, 8, 320, 1_040, 1_000,
        ));
        assert!(source_projectile_step_contains(
            4, 24, 2, 3, 1_000, 1_000, 1_000, 1_000, 16, 8, 320, 1_040, 1_000,
        ));
        assert!(source_projectile_step_contains(
            4, 24, 2, 4, 1_000, 1_000, 1_000, 1_000, 16, 8, 320, 1_040, 1_000,
        ));
        assert_eq!(
            source_projectile_step_endpoint(4, 24, 3, 1_000, 1_000, 1_000, 1_000, 16),
            Some((1_047, 1_000)),
        );
        assert_eq!(
            source_projectile_step_startpoint(4, 24, 2, 1_000, 1_000, 1_000, 1_000, 16),
            Some((1_032, 1_000)),
        );
        assert_eq!(
            source_projectile_step_hit_point(
                4, 24, 2, 4, 1_000, 1_000, 1_000, 1_000, 16, 8, 1_040, 1_000,
            ),
            Some((1_032, 1_000)),
            "retirement uses the first colliding projectile sample, not the NPC anchor",
        );
        assert_eq!(
            source_projectile_step_first_point_where(
                4,
                24,
                2,
                4,
                1_000,
                1_000,
                1_000,
                1_000,
                16,
                |x, _| x >= 1_044,
            ),
            Some((1_044, 1_000)),
            "obstacle retirement uses the first blocked sample, not the slice endpoint",
        );

        // A tracking frame aims from the fixed origin to the target's current
        // position, rather than retaining the accepted cast coordinate.
        assert!(source_projectile_step_contains(
            10, 0, 2, 3, 1_000, 1_000, 1_000, 1_100, 16, 8, 320, 1_000, 1_040,
        ));
        assert!(!source_projectile_step_contains(
            10, 0, 2, 3, 1_000, 1_000, 1_000, 1_100, 16, 8, 320, 1_040, 1_000,
        ));
    }

    #[test]
    fn upgrade_increases_level() {
        let mut p = make_player();
        p.level = 15;
        let t = make_attack_skill();
        learn_first_level(&mut p, &t);
        let new_level = upgrade_skill(&mut p, &catalogue_with(&t), &t).unwrap();
        assert_eq!(new_level, 2);
        assert_eq!(p.fight_pts, 8);
    }

    #[test]
    fn first_point_gate_reads_section_zero_not_init() {
        // Arrange: 光影流行 has 需要点数=10 only in [Init]; KsSkill::LoadFile
        // reads the first-point gate from [0] (KsSkill.cpp:64-72), which has none.
        let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");

        // Act
        let catalogue = SkillCatalogue::load_required(&data_dir).expect("required catalogue");

        // Assert
        let template = catalogue.get_by_id("儒家/火系/009").expect("光影流行");
        assert_eq!(template.unlock.fight_point_cost, 0);
        assert_eq!(template.unlock.req_level, 6);
    }

    #[test]
    fn source_learning_creates_level_zero_without_spending_points() {
        let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let catalogue = SkillCatalogue::load_required(&data_dir).expect("required catalogue");
        let template = catalogue
            .get_by_id("儒家/火系/014")
            .expect("selected 三昧真火");
        let mut player = PlayerState {
            profession: xlqy3_shared::models::Profession::Scholar,
            level: 1,
            fight_pts: 7,
            ..PlayerState::default()
        };

        learn_skill(&mut player, template).expect("source AddSpcSkill");
        assert_eq!(
            (
                player.skills[0].skill_id.as_str(),
                player.skills[0].level,
                player.fight_pts,
            ),
            ("儒家/火系/014", 0, 7),
        );

        let mut wrong_profession = PlayerState {
            profession: xlqy3_shared::models::Profession::Taoist,
            ..PlayerState::default()
        };
        assert_eq!(
            learn_skill(&mut wrong_profession, template),
            Err("Profession requirement not met".into()),
        );
        assert!(wrong_profession.skills.is_empty());
    }

    fn selected_entry(
        catalogue: &SkillCatalogue,
        id: &str,
        level: u8,
    ) -> xlqy3_shared::models::SkillEntry {
        let template = catalogue.get_by_id(id).expect("selected skill");
        xlqy3_shared::models::SkillEntry {
            skill_id: id.into(),
            name: template.name.clone(),
            level,
            exp: 0,
            cooldown_ticks: 0,
        }
    }

    #[test]
    fn selected_combat_upgrade_uses_school_total_and_one_point_cost() {
        let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let catalogue = SkillCatalogue::load_required(&data_dir).expect("required catalogue");
        let template = catalogue
            .get_by_id("儒家/火系/015")
            .expect("selected high-tier skill")
            .clone();
        let mut player = PlayerState {
            profession: xlqy3_shared::models::Profession::Scholar,
            level: 62,
            fight_pts: 3,
            ..PlayerState::default()
        };
        for (id, level) in [
            ("儒家/火系/001", 10),
            ("儒家/火系/002", 10),
            ("儒家/火系/003", 10),
            ("儒家/火系/004", 10),
            ("儒家/火系/005", 10),
            ("儒家/火系/006", 9),
        ] {
            player.skills.push(selected_entry(&catalogue, id, level));
        }
        learn_skill(&mut player, &template).expect("learn level-zero high-tier skill");

        assert_eq!(
            upgrade_skill(&mut player, &catalogue, &template),
            Err("Need 60 school points".into()),
        );
        assert_eq!(player.fight_pts, 3, "failed gate spends nothing");
        player.skills[5].level = 10;
        assert_eq!(upgrade_skill(&mut player, &catalogue, &template), Ok(1),);
        assert_eq!(
            player.fight_pts, 2,
            "Windows AddFightPoint spends exactly one point",
        );
    }

    #[test]
    fn selected_prior_skill_gate_and_cast_item_are_not_confused() {
        let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let catalogue = SkillCatalogue::load_required(&data_dir).expect("required catalogue");
        let ultimate = catalogue
            .get_by_id("儒家/火系/017")
            .expect("selected prerequisite skill")
            .clone();
        let mut scholar = PlayerState {
            profession: xlqy3_shared::models::Profession::Scholar,
            level: 92,
            fight_pts: 2,
            ..PlayerState::default()
        };
        for id in [
            "儒家/火系/001",
            "儒家/火系/002",
            "儒家/火系/003",
            "儒家/火系/004",
            "儒家/火系/005",
            "儒家/火系/006",
            "儒家/火系/007",
            "儒家/火系/008",
            "儒家/火系/009",
        ] {
            scholar.skills.push(selected_entry(&catalogue, id, 10));
        }
        learn_skill(&mut scholar, &ultimate).expect("learn ultimate at level zero");
        assert_eq!(
            upgrade_skill(&mut scholar, &catalogue, &ultimate),
            Err("Need level 5 天默人间".into()),
        );
        scholar
            .skills
            .push(selected_entry(&catalogue, "儒家/火系/015", 5));
        assert_eq!(upgrade_skill(&mut scholar, &catalogue, &ultimate), Ok(1),);

        let talisman = catalogue
            .get_by_id("道家/符术/002")
            .expect("selected item-requiring cast skill")
            .clone();
        let mut taoist = PlayerState {
            profession: xlqy3_shared::models::Profession::Taoist,
            level: 8,
            fight_pts: 2,
            ..PlayerState::default()
        };
        learn_skill(&mut taoist, &talisman).expect("learn talisman skill");
        upgrade_skill(&mut taoist, &catalogue, &talisman).expect("buy level one");
        assert_eq!(
            upgrade_skill(&mut taoist, &catalogue, &talisman),
            Ok(2),
            "需要物品 is a cast gate, not an AddPoint gate",
        );
    }

    fn new_character_with_free_ranks(catalogue: &SkillCatalogue) -> PlayerState {
        let mut player = PlayerState {
            profession: xlqy3_shared::models::Profession::Scholar,
            level: 1,
            live_pts: 1,
            ..PlayerState::default()
        };
        crate::starter_pack::skills::grant_all(&mut player, catalogue).expect("grant");
        player
    }

    #[test]
    fn free_life_rank_does_not_count_as_spent_life_points() {
        // Arrange
        let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let catalogue = SkillCatalogue::load_required(&data_dir).expect("required catalogue");
        let mut player = new_character_with_free_ranks(&catalogue);

        // Act
        refresh_source_total_points(&mut player, &catalogue);
        let (_, level) = xlqy3_shared::formulas::add_exp(&mut player, 17);

        // Assert
        assert_eq!(player.source_total_points[3], 0, "13 free ranks are unspent");
        assert_eq!(level, 3);
        assert_eq!(player.live_pts, 3, "one 生活点 per level, as in the source");
    }

    #[test]
    fn login_life_point_fixup_restores_the_withheld_allowance_once() {
        // Arrange: a level-20 character that was withheld points while the
        // 13 free ranks counted as spent, with 3 ranks bought above rank 5.
        let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let catalogue = SkillCatalogue::load_required(&data_dir).expect("required catalogue");
        let mut player = new_character_with_free_ranks(&catalogue);
        player.level = 20;
        let mining = player
            .skills
            .iter_mut()
            .find(|entry| entry.skill_id == "生活/挖矿")
            .expect("mining granted");
        mining.level = 8;
        player.live_pts = 1;

        // Act
        let first = restore_life_point_allowance(&mut player, &catalogue);
        let after_first = player.live_pts;
        let second = restore_life_point_allowance(&mut player, &catalogue);

        // Assert
        assert!(first);
        assert_eq!(after_first, 17, "level 20 minus 3 bought ranks");
        assert!(!second, "idempotent");
        assert_eq!(player.live_pts, 17);
    }

    #[test]
    fn login_life_point_fixup_uses_the_previous_stage_floor_after_ascension() {
        // Arrange
        let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let catalogue = SkillCatalogue::load_required(&data_dir).expect("required catalogue");
        let mut player = new_character_with_free_ranks(&catalogue);
        player.asc_class = xlqy3_shared::models::AscClass::First;
        player.level = 10;
        player.live_pts = 47;

        // Act
        let changed = restore_life_point_allowance(&mut player, &catalogue);

        // Assert (GameMain.cpp:18220-18224, floor 60 for class 1)
        assert!(changed);
        assert_eq!(player.live_pts, 60);
    }

    #[test]
    fn selected_life_and_catch_proficiency_formulas_match_add_live_point() {
        let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let catalogue = SkillCatalogue::load_required(&data_dir).expect("required catalogue");
        let mining = catalogue
            .get_by_id("生活/挖矿")
            .expect("selected mining skill")
            .clone();
        let mut player = PlayerState {
            live_pts: 2,
            ..PlayerState::default()
        };
        learn_skill(&mut player, &mining).expect("learn mining");
        player.skills[0].exp = 99;
        assert_eq!(
            upgrade_skill(&mut player, &catalogue, &mining),
            Err("Need 100 proficiency".into()),
        );
        player.skills[0].exp = 100;
        assert_eq!(upgrade_skill(&mut player, &catalogue, &mining), Ok(1));
        assert_eq!((player.live_pts, player.skills[0].exp), (1, 0));

        let catch = catalogue
            .get_by_id("生活/捕捉")
            .expect("selected catch skill")
            .clone();
        learn_skill(&mut player, &catch).expect("learn catch");
        assert_eq!(
            upgrade_skill(&mut player, &catalogue, &catch),
            Ok(1),
            "catch level zero requires 50 * 0² proficiency",
        );
        assert_eq!(player.live_pts, 0);
    }

    #[test]
    fn source_catalogue_loads_ids_and_rejects_ambiguous_display_names() {
        let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let catalogue = SkillCatalogue::load(&data_dir);
        assert_eq!(catalogue.by_id.len(), 334);
        assert_eq!(catalogue.by_name.len(), 208);

        let template = catalogue
            .get_by_name("三昧真火")
            .expect("unique source display name");
        assert_eq!(template.id, "儒家/火系/014");
        assert_eq!((template.func.as_str(), template.kind), ("3", 1));
        assert_eq!(template.levels[0].percent, 1);
        assert_eq!(template.levels[0].attack.as_ref().unwrap().magic, -60);
        assert_eq!(template.levels[0].attack.as_ref().unwrap().fire, 175);

        assert!(catalogue.get_by_name("烟花").is_none());
        assert!(catalogue.get_by_id("儒家/冰系/004").is_some());
        assert_eq!(
            catalogue.source_classification_by_name("明心一念"),
            Some((3, 3)),
            "player and monster aliases agree on the reset classification"
        );
        assert_eq!(
            catalogue.source_classification_by_name("烟花"),
            Some((0, 0)),
            "all seventeen display-identical effect entries agree"
        );
        assert_eq!(catalogue.source_classification_by_name("不存在"), None);
        assert_eq!(
            catalogue.source_internal_name_is_life_by_name("采矿"),
            Some(true)
        );
        assert_eq!(
            catalogue.source_internal_name_is_life_by_name("三昧真火"),
            Some(false)
        );
        assert_eq!(
            catalogue.source_internal_name_is_life_by_name("烟花"),
            Some(false),
            "duplicate display names agree on source path family"
        );
        assert_eq!(
            catalogue.source_internal_name_is_life_by_name("不存在"),
            None
        );
    }

    #[test]
    fn selected_player_catalogue_has_an_explicit_function_route() {
        let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let catalogue = SkillCatalogue::load_required(&data_dir).expect("required catalogue");
        let player_templates = catalogue
            .by_id
            .values()
            .filter(|template| is_player_learnable_template(template))
            .collect::<Vec<_>>();
        assert_eq!(
            player_templates.len(),
            166,
            "selected player catalogue count changed; audit the dispatch table",
        );

        let mut counts = HashMap::<SourceSkillFunction, usize>::new();
        let mut effect_routes = HashSet::<String>::new();
        for template in &player_templates {
            let function = source_skill_function(template).unwrap_or_else(|| {
                panic!(
                    "player skill '{}' has unsupported source function '{}'",
                    template.id, template.func
                )
            });
            *counts.entry(function).or_default() += 1;
            assert_eq!(
                function.active_cast_rejection().is_some(),
                matches!(
                    function,
                    SourceSkillFunction::Passive | SourceSkillFunction::Life
                ),
                "{} has the wrong active-cast route",
                template.id,
            );
            for level in &template.levels {
                effect_routes.extend(
                    level
                        .effects
                        .keys()
                        .map(|effect| format!("{}:{effect}", template.func)),
                );
            }
        }

        assert_eq!(
            counts,
            HashMap::from([
                (SourceSkillFunction::Passive, 18),
                (SourceSkillFunction::Enhance, 41),
                (SourceSkillFunction::Recover, 8),
                (SourceSkillFunction::Attack, 53),
                (SourceSkillFunction::Rebound, 8),
                (SourceSkillFunction::Immunity, 4),
                (SourceSkillFunction::Lower, 10),
                (SourceSkillFunction::Relive, 1),
                (SourceSkillFunction::Turn, 3),
                (SourceSkillFunction::Append, 2),
                (SourceSkillFunction::Summon, 5),
                (SourceSkillFunction::Catch, 1),
                (SourceSkillFunction::Life, 12),
            ]),
        );
        assert_eq!(
            effect_routes,
            [
                "0:accuracy",
                "0:super",
                "1:accuracy",
                "1:attack_wu",
                "1:cool",
                "1:defend_wu",
                "1:dodge",
                "1:find_hide",
                "1:fixup",
                "1:hide",
                "1:mana_life",
                "1:move",
                "1:no_expend",
                "1:random",
                "1:speed",
                "1:suck",
                "1:thew_life",
                "2:summon_life",
                "2:trans_life",
                "2:unchain",
                "3:faint",
                "3:fixup",
                "3:speed",
                "5:faint",
                "5:fixup",
                "5:speed",
                "6:accuracy",
                "6:dodge",
                "6:faint",
                "6:fixup",
                "6:speed",
                "8:attack_wu",
                "8:defend_wu",
                "9:faint",
                "9:fixup",
            ]
            .into_iter()
            .map(str::to_owned)
            .collect::<HashSet<_>>(),
            "selected player effect channels changed; audit their authoritative handlers",
        );
    }

    #[test]
    fn typed_semantic_plan_covers_every_player_skill_and_composite_outcome() {
        let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let catalogue = SkillCatalogue::load_required(&data_dir).expect("required catalogue");
        let player_templates = catalogue
            .by_id
            .values()
            .filter(|template| is_player_learnable_template(template))
            .collect::<Vec<_>>();
        assert_eq!(player_templates.len(), 166);
        assert!(player_templates.iter().all(|template| {
            template.semantic.activation.variant_name().is_some()
                && template.semantic.function.variant_name().is_some()
                && template.semantic.target.variant_name().is_some()
                && template.semantic.delivery.variant_name().is_some()
                && !template.semantic.outcomes.is_empty()
                && template.semantic.outcomes.iter().all(|outcome| {
                    outcome.kind.variant_name().is_some()
                        && outcome.channel.variant_name().is_some()
                        && outcome.operation.variant_name().is_some()
                        && outcome.lifecycle.variant_name().is_some()
                        && outcome.value_source.variant_name().is_some()
                })
        }));

        let melee = catalogue
            .get_by_id("释家/武道/015")
            .expect("typed melee skill");
        assert!(melee.semantic.outcomes.iter().any(|outcome| {
            outcome.kind == p::SkillOutcomeKindStorage::Damage
                && outcome.channel == p::SkillOutcomeChannelStorage::Phys
        }));
        assert!(melee.semantic.outcomes.iter().any(|outcome| {
            outcome.kind == p::SkillOutcomeKindStorage::Root
                && outcome.value_source == p::SkillValueSourceStorage::EffectFixup
        }));

        let heal = catalogue
            .get_by_id("道家/符术/002")
            .expect("typed healing skill");
        assert!(heal.semantic.outcomes.iter().any(|outcome| {
            outcome.kind == p::SkillOutcomeKindStorage::RestoreResource
                && outcome.channel == p::SkillOutcomeChannelStorage::Life
                && outcome.operation == p::SkillOutcomeOperationStorage::Restore
        }));

        let revive = catalogue
            .get_by_id("道家/符术/007")
            .expect("typed revive skill");
        assert!(revive.semantic.outcomes.iter().any(|outcome| {
            outcome.kind == p::SkillOutcomeKindStorage::Revive
                && outcome.operation == p::SkillOutcomeOperationStorage::Revive
        }));
    }

    #[test]
    fn every_active_player_skill_reaches_a_concrete_runtime_primitive() {
        let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let catalogue = SkillCatalogue::load_required(&data_dir).expect("required catalogue");
        let mut active = 0;
        let mut rejected_active_cast = 0;
        for template in catalogue
            .by_id
            .values()
            .filter(|template| is_player_learnable_template(template))
        {
            let function = source_skill_function(template)
                .unwrap_or_else(|| panic!("{} has no function route", template.id));
            if let Some(reason) = function.active_cast_rejection() {
                rejected_active_cast += 1;
                assert!(
                    matches!(
                        function,
                        SourceSkillFunction::Passive | SourceSkillFunction::Life
                    ),
                    "{} was rejected for the wrong runtime class: {reason}",
                    template.id,
                );
                continue;
            }
            active += 1;
            let entry = SkillEntry {
                skill_id: template.id.clone(),
                name: template.name.clone(),
                level: 1,
                cooldown_ticks: 0,
                ..SkillEntry::default()
            };
            let level = runtime_level_for_entry(template, &entry)
                .unwrap_or_else(|| panic!("{} has no executable level", template.id));
            if function.is_offensive() {
                let schedule = source_impact_schedule(
                    template.move_code,
                    1,
                    &level,
                    &template.anim_timing,
                    1_000,
                    1_000,
                    1_192,
                    1_096,
                );
                assert!(
                    !schedule.is_empty(),
                    "{} has no impact schedule",
                    template.id
                );
                let phases = schedule
                    .iter()
                    .map(|impact| impact.geometry_phase)
                    .collect::<HashSet<_>>();
                let completed = schedule
                    .iter()
                    .filter(|impact| impact.completes_object)
                    .map(|impact| impact.geometry_phase)
                    .collect::<HashSet<_>>();
                assert_eq!(
                    phases, completed,
                    "{} has a geometry object with no authoritative retirement",
                    template.id,
                );
                continue;
            }
            match function {
                SourceSkillFunction::Summon => {
                    let intent = crate::summons::resolve_player_skill_intent(
                        "tester",
                        100,
                        "杭州城",
                        1_000,
                        1_000,
                        0,
                        template,
                        &level,
                        1,
                    )
                    .unwrap_or_else(|error| {
                        panic!("{} summon primitive failed: {error}", template.id)
                    });
                    assert!(
                        intent.template.template_id.contains(&template.id),
                        "{} summon intent lost its source identity",
                        template.id,
                    );
                }
                SourceSkillFunction::Relive => {
                    let mut player = make_player();
                    player.dead = true;
                    player.life = 0;
                    crate::death::revive_on_site_with_life_max(
                        &mut player,
                        crate::death::REVIVE_OTHER_PLAYER,
                        1,
                        true,
                        100,
                    )
                    .unwrap_or_else(|error| {
                        panic!("{} revive primitive failed: {error:?}", template.id)
                    });
                    assert!(!player.dead, "{} did not clear death", template.id);
                }
                _ => {
                    let mut player = make_player();
                    player.life = 1;
                    player.thew = 1;
                    player.mana = 1;
                    let changed = crate::effects::apply_player_skill(
                        &mut player,
                        &catalogue,
                        template,
                        &level,
                    );
                    let uses_session_owned_primitive = level
                        .effects
                        .get("summon_life")
                        .is_some_and(|value| *value > 0);
                    assert!(
                        changed || uses_session_owned_primitive,
                        "{} reached its primitive but produced no typed state change",
                        template.id,
                    );
                }
            }
        }
        assert_eq!(active, 136);
        assert_eq!(rejected_active_cast, 30);
    }

    #[test]
    fn unknown_source_function_fails_closed() {
        let mut template = make_attack_skill();
        template.func = "99".into();
        assert_eq!(source_skill_function(&template), None);
    }

    #[test]
    fn legacy_player_skill_names_migrate_to_unique_player_source_ids() {
        let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let catalogue = SkillCatalogue::load_required(&data_dir).expect("required catalogue");
        let mut player = PlayerState::default();
        player.skills = vec![
            SkillEntry {
                skill_id: String::new(),
                name: "内观一念".into(),
                level: 4,
                exp: 0,
                cooldown_ticks: 6,
            },
            SkillEntry {
                skill_id: String::new(),
                name: "采矿".into(),
                level: 7,
                exp: 345,
                cooldown_ticks: 4,
            },
        ].into();

        assert!(catalogue
            .normalize_player_skills(&mut player)
            .expect("deterministic legacy migration"));
        assert_eq!(player.skills[0].skill_id, "儒家/电系/001");
        assert_eq!(player.skills[1].skill_id, "生活/挖矿");
        assert!(
            !catalogue
                .normalize_player_skills(&mut player)
                .expect("idempotent validation"),
            "already-migrated entries must not trigger another save",
        );
    }

    #[test]
    fn forged_unknown_and_non_player_skill_ids_fail_closed() {
        let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let catalogue = SkillCatalogue::load_required(&data_dir).expect("required catalogue");
        let monster_skill = catalogue
            .get_by_id("怪物/内观一念")
            .expect("selected monster skill");
        assert_eq!(
            learn_skill(&mut PlayerState::default(), monster_skill),
            Err("Skill is not player-learnable".into()),
            "the learning entry point itself must reject non-player catalogue rows",
        );
        for entry in [
            SkillEntry {
                skill_id: "不存在/001".into(),
                name: "内观一念".into(),
                ..SkillEntry::default()
            },
            SkillEntry {
                skill_id: "怪物/内观一念".into(),
                name: "内观一念".into(),
                ..SkillEntry::default()
            },
            SkillEntry {
                skill_id: "儒家/电系/001".into(),
                name: "伪造显示名".into(),
                ..SkillEntry::default()
            },
            SkillEntry {
                skill_id: String::new(),
                name: "烟花".into(),
                ..SkillEntry::default()
            },
        ] {
            let mut player = PlayerState {
                skills: vec![entry].into(),
                ..PlayerState::default()
            };
            assert!(catalogue.normalize_player_skills(&mut player).is_err());
        }
    }

    #[test]
    fn duplicate_stable_skill_ids_fail_closed() {
        let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let catalogue = SkillCatalogue::load_required(&data_dir).expect("required catalogue");
        let entry = SkillEntry {
            skill_id: "生活/制药".into(),
            name: "制药".into(),
            ..SkillEntry::default()
        };
        let mut player = PlayerState {
            skills: vec![entry.clone(), entry].into(),
            ..PlayerState::default()
        };
        assert!(catalogue.normalize_player_skills(&mut player).is_err());
    }

    #[test]
    fn shipped_life_skill_filename_aliases_resolve_to_stable_selected_ids() {
        let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let catalogue = SkillCatalogue::load_required(&data_dir).expect("required catalogue");
        for (legacy, expected) in [
            ("生活/制帽", "生活/头戴"),
            ("生活/制护腕", "生活/腕戴"),
            ("生活/制武器", "生活/武器"),
            ("生活/制衣服", "生活/身穿"),
            ("生活/采矿", "生活/挖矿"),
        ] {
            assert_eq!(
                catalogue
                    .player_template_for_source_reference(legacy)
                    .map(|template| template.id.as_str()),
                Some(expected),
            );
        }
        assert!(
            catalogue
                .player_template_for_source_reference("怪物/内观一念")
                .is_none(),
            "task AddSkill must not install a monster definition",
        );
    }

    #[test]
    fn every_learnable_level_carries_each_per_level_bonus_of_its_skill() {
        // Arrange: a bonus (会心, 命中率, 命中, life, ...) that a skill grants
        // at any learnable level must have a row value at every learnable
        // level 1..=max_level. A blank or truncated row (圣地诀 [10] had
        // `会心=`) silently grants nothing when the player trains that level.
        let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let catalogue = SkillCatalogue::load_required(&data_dir).expect("required catalogue");
        let mut gaps = Vec::new();
        let mut templates: Vec<&SkillTemplate> = catalogue.by_id.values().collect();
        templates.sort_by(|a, b| a.id.cmp(&b.id));

        // Act
        for template in templates {
            if matches!(
                source_skill_function(template),
                Some(SourceSkillFunction::Life | SourceSkillFunction::Catch)
            ) {
                // Life and catch skills read every level field from [Init].
                continue;
            }
            let max = usize::from(template.max_level);
            if template.levels.len() < max {
                gaps.push(format!(
                    "{} {}: {} level rows for max_level {max}",
                    template.id,
                    template.name,
                    template.levels.len()
                ));
                continue;
            }
            let learnable = &template.levels[..max];
            let bonuses = |level: &SkillLevel| {
                let stats = &level.stat_bonus;
                let mut values: Vec<(String, i32)> = [
                    ("bonus_life", stats.bonus_life),
                    ("bonus_thew", stats.bonus_thew),
                    ("bonus_mana", stats.bonus_mana),
                    ("bonus_accuracy", stats.bonus_accuracy),
                    ("bonus_dodge", stats.bonus_dodge),
                ]
                .into_iter()
                .map(|(key, value)| (key.to_string(), value))
                .collect();
                values.extend(
                    level
                        .effects
                        .iter()
                        .map(|(key, value)| (format!("effects.{key}"), *value)),
                );
                values
            };
            let mut granted: Vec<String> = learnable
                .iter()
                .flat_map(bonuses)
                .filter(|(_, value)| *value != 0)
                .map(|(key, _)| key)
                .collect();
            granted.sort();
            granted.dedup();
            for key in granted {
                for (index, level) in learnable.iter().enumerate() {
                    let value = bonuses(level)
                        .into_iter()
                        .find(|(name, _)| *name == key)
                        .map_or(0, |(_, value)| value);
                    if value == 0 {
                        gaps.push(format!(
                            "{} {} level {}: no {key}",
                            template.id,
                            template.name,
                            index + 1
                        ));
                    }
                }
            }
        }

        // Assert
        assert!(
            gaps.is_empty(),
            "skill levels without data:\n{}",
            gaps.join("\n")
        );
    }
}
